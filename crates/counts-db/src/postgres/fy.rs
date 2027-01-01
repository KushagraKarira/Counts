use super::*;
use chrono::{Datelike, Local};
use counts_core::{FinancialYear, indian_fy_for_date};

impl PostgresStore {
    /// Ensures the Indian financial year (1 April – 31 March) for `date` exists and returns it.
    pub(super) async fn ensure_fy_for_date(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        date: NaiveDate,
    ) -> Result<FinancialYear, DbError> {
        if let Some(row) = sqlx::query(
            r#"SELECT id, firm_id, label, start_date, end_date, is_closed
               FROM financial_years
               WHERE firm_id = $1 AND $2 BETWEEN start_date AND end_date
               ORDER BY start_date DESC
               LIMIT 1"#,
        )
        .bind(self.firm_id)
        .bind(date)
        .fetch_optional(&mut **tx)
        .await?
        {
            return Ok(fy_from_row(&row));
        }

        let (label, start_date, end_date) = indian_fy_for_date(date);
        let id = Uuid::new_v4();
        let row = sqlx::query(
            r#"INSERT INTO financial_years (id, firm_id, label, start_date, end_date, is_closed)
               VALUES ($1, $2, $3, $4, $5, FALSE)
               ON CONFLICT (firm_id, label) DO UPDATE SET label = EXCLUDED.label
               RETURNING id, firm_id, label, start_date, end_date, is_closed"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(&label)
        .bind(start_date)
        .bind(end_date)
        .fetch_one(&mut **tx)
        .await?;
        Ok(fy_from_row(&row))
    }

    /// Rejects posting or voiding entries dated inside a closed financial year.
    pub(super) async fn assert_date_in_open_fy(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
        date: NaiveDate,
    ) -> Result<(), DbError> {
        let fy = self.ensure_fy_for_date(tx, date).await?;
        if fy.is_closed {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                format!(
                    "Financial Year {} ({} to {}) is closed. Re-open or post in an open year starting 1 April.",
                    fy.label,
                    fy.start_date.format("%d-%m-%Y"),
                    fy.end_date.format("%d-%m-%Y"),
                ),
            )));
        }
        Ok(())
    }

    pub async fn list_financial_years(&self) -> Result<Vec<FinancialYear>, DbError> {
        let mut tx = self.pool.begin().await?;
        let today = Local::now().date_naive();
        self.ensure_fy_for_date(&mut tx, today).await?;
        tx.commit().await?;

        let rows = sqlx::query(
            r#"SELECT id, firm_id, label, start_date, end_date, is_closed
               FROM financial_years
               WHERE firm_id = $1
               ORDER BY start_date DESC"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.iter().map(fy_from_row).collect())
    }

    /// Closes a financial year (ending 31 March) and opens the next Indian FY starting 1 April.
    pub async fn close_financial_year(
        &self,
        fy_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<FinancialYear, DbError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            r#"SELECT id, firm_id, label, start_date, end_date, is_closed
               FROM financial_years
               WHERE id = $1 AND firm_id = $2
               FOR UPDATE"#,
        )
        .bind(fy_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| DbError::NotFound("Financial year not found".into()))?;

        let fy = fy_from_row(&row);
        if fy.is_closed {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                format!("Financial Year {} is already closed.", fy.label),
            )));
        }

        sqlx::query(
            r#"UPDATE financial_years SET is_closed = TRUE
               WHERE id = $1 AND firm_id = $2"#,
        )
        .bind(fy_id)
        .bind(self.firm_id)
        .execute(&mut *tx)
        .await?;

        // Open the next financial year starting 1 April immediately after fy.end_date
        let next_start = fy
            .end_date
            .succ_opt()
            .unwrap_or_else(|| NaiveDate::from_ymd_opt(fy.end_date.year(), 4, 1).unwrap_or(fy.end_date));
        let next_fy = self.ensure_fy_for_date(&mut tx, next_start).await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'financial_year', $2, 'fy_close', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(fy_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({
            "closed_fy": fy.label,
            "opened_fy": next_fy.label,
            "opened_start": next_fy.start_date.to_string(),
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(next_fy)
    }
}

fn fy_from_row(r: &sqlx::postgres::PgRow) -> FinancialYear {
    FinancialYear {
        id: r.get("id"),
        firm_id: r.get("firm_id"),
        label: r.get("label"),
        start_date: r.get("start_date"),
        end_date: r.get("end_date"),
        is_closed: r.get("is_closed"),
    }
}
