use super::*;
use counts_core::{
    NewStorageLotRequest, StorageDispatchRequest, StorageLocation, StorageLot, StorageLotStatus,
    StorageMovement,
};

impl PostgresStore {
    pub async fn list_storage_lots(
        &self,
    ) -> Result<(Vec<StorageLot>, Vec<StorageMovement>), DbError> {
        let lot_rows = sqlx::query(
            r#"SELECT id, firm_id, lot_no, party_id, party_name, commodity_name,
                      location, chamber, inward_date, initial_qty, remaining_qty,
                      weight_kg, rent_rate_per_pkg_day, status, notes, created_by, created_at
               FROM storage_lots
               WHERE firm_id = $1
               ORDER BY inward_date DESC, created_at DESC"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        let lots = lot_rows
            .into_iter()
            .map(|r| StorageLot {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                lot_no: r.get("lot_no"),
                party_id: r.get("party_id"),
                party_name: r.get("party_name"),
                commodity_name: r.get("commodity_name"),
                location: StorageLocation::from_db(r.get::<String, _>("location").as_str()),
                chamber: r.get("chamber"),
                inward_date: r.get("inward_date"),
                initial_qty: r.get("initial_qty"),
                remaining_qty: r.get("remaining_qty"),
                weight_kg: r.get("weight_kg"),
                rent_rate_per_pkg_day: r.get("rent_rate_per_pkg_day"),
                status: StorageLotStatus::from_db(r.get::<String, _>("status").as_str()),
                notes: r.get("notes"),
                created_by: r.get("created_by"),
                created_at: r.get("created_at"),
            })
            .collect();

        let mov_rows = sqlx::query(
            r#"SELECT id, firm_id, lot_id, movement_date, qty_out, rent_charged, notes, created_by, created_at
               FROM storage_movements
               WHERE firm_id = $1
               ORDER BY movement_date DESC, created_at DESC"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        let movements = mov_rows
            .into_iter()
            .map(|r| StorageMovement {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                lot_id: r.get("lot_id"),
                movement_date: r.get("movement_date"),
                qty_out: r.get("qty_out"),
                rent_charged: r.get("rent_charged"),
                notes: r.get("notes"),
                created_by: r.get("created_by"),
                created_at: r.get("created_at"),
            })
            .collect();

        Ok((lots, movements))
    }

    pub async fn create_storage_lot(
        &self,
        req: NewStorageLotRequest,
        workstation: Option<&str>,
    ) -> Result<StorageLot, DbError> {
        if req.qty <= 0 {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Quantity must be greater than zero.".into(),
            )));
        }
        let lot_no = req.lot_no.trim().to_string();
        let commodity_name = req.commodity_name.trim().to_string();
        if lot_no.is_empty() || commodity_name.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "lot number and fruit/commodity",
            )));
        }
        let id = Uuid::new_v4();
        let now = Utc::now();
        let chamber = req
            .chamber
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);

        let mut tx = self.pool.begin().await?;
        sqlx::query(
            r#"INSERT INTO storage_lots (
                   id, firm_id, lot_no, party_id, party_name, commodity_name,
                   location, chamber, inward_date, initial_qty, remaining_qty,
                   weight_kg, rent_rate_per_pkg_day, status, notes, created_by, created_at
               ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $10, $11, $12, 'in_storage', $13, $14, $15)"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(&lot_no)
        .bind(req.party_id)
        .bind(req.party_name.trim())
        .bind(&commodity_name)
        .bind(req.location.as_str())
        .bind(&chamber)
        .bind(req.inward_date)
        .bind(req.qty)
        .bind(req.weight_kg.abs().round_dp(3))
        .bind(req.rent_rate_per_pkg_day.abs().round_dp(2))
        .bind(req.notes.trim())
        .bind(req.created_by.trim())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'storage_lot', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(req.created_by.trim())
        .bind(workstation)
        .bind(serde_json::json!({ "lot_no": lot_no, "qty": req.qty, "location": req.location.as_str() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(StorageLot {
            id,
            firm_id: self.firm_id,
            lot_no,
            party_id: req.party_id,
            party_name: req.party_name.trim().to_string(),
            commodity_name,
            location: req.location,
            chamber,
            inward_date: req.inward_date,
            initial_qty: req.qty,
            remaining_qty: req.qty,
            weight_kg: req.weight_kg.abs().round_dp(3),
            rent_rate_per_pkg_day: req.rent_rate_per_pkg_day.abs().round_dp(2),
            status: StorageLotStatus::InStorage,
            notes: req.notes.trim().to_string(),
            created_by: req.created_by.trim().to_string(),
            created_at: now,
        })
    }

    pub async fn dispatch_storage_lot(
        &self,
        req: StorageDispatchRequest,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        if req.qty_out <= 0 {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Outward quantity must be greater than zero.".into(),
            )));
        }
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT remaining_qty, status FROM storage_lots WHERE id = $1 AND firm_id = $2 FOR UPDATE",
        )
        .bind(req.lot_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| DbError::NotFound("Storage lot not found".into()))?;

        let rem: i32 = row.get("remaining_qty");
        let status_str: String = row.get("status");
        if status_str == "voided" {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                "Cannot dispatch from a voided lot.".into(),
            )));
        }
        if req.qty_out > rem {
            return Err(DbError::Core(counts_core::CoreError::InvalidVoucher(
                format!("Only {rem} package(s) remaining in this lot."),
            )));
        }
        let new_rem = rem - req.qty_out;
        let new_status = if new_rem == 0 { "cleared" } else { "partial" };

        sqlx::query(
            "UPDATE storage_lots SET remaining_qty = $3, status = $4 WHERE id = $1 AND firm_id = $2",
        )
        .bind(req.lot_id)
        .bind(self.firm_id)
        .bind(new_rem)
        .bind(new_status)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO storage_movements (id, firm_id, lot_id, movement_date, qty_out, rent_charged, notes, created_by)
               VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
        )
        .bind(Uuid::new_v4())
        .bind(self.firm_id)
        .bind(req.lot_id)
        .bind(req.movement_date)
        .bind(req.qty_out)
        .bind(req.rent_charged.abs().round_dp(2))
        .bind(req.notes.trim())
        .bind(req.created_by.trim())
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'storage_lot', $2, 'dispatch', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(req.lot_id)
        .bind(req.created_by.trim())
        .bind(workstation)
        .bind(serde_json::json!({ "qty_out": req.qty_out, "rent_charged": req.rent_charged }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn void_storage_lot(
        &self,
        lot_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let res = sqlx::query(
            "UPDATE storage_lots SET status = 'voided' WHERE id = $1 AND firm_id = $2",
        )
        .bind(lot_id)
        .bind(self.firm_id)
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Storage lot not found".into()));
        }
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'storage_lot', $2, 'void', $3, $4, '{}'::jsonb)"#,
        )
        .bind(self.firm_id)
        .bind(lot_id)
        .bind(actor)
        .bind(workstation)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }
}
