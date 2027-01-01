use super::*;

impl PostgresStore {
    pub async fn load_crate_snapshot(&self, today: NaiveDate) -> Result<CrateSnapshot, DbError> {
        let crate_types = self.fetch_crate_types().await?;
        let parties = self.fetch_parties().await?;
        let party_types: HashMap<Uuid, PartyType> =
            parties.into_iter().map(|p| (p.id, p.party_type)).collect();

        let rows = sqlx::query(
            r#"SELECT id, firm_id, movement_no, movement_prefix, movement_date,
                      party_id, party_name_snap, crate_type_id, crate_type_name,
                      movement_type, quantity, deposit_rate, trade_id, notes,
                      status, void_reason, created_by, workstation, created_at
               FROM crate_movements
               WHERE firm_id = $1
               ORDER BY movement_date DESC, created_at DESC, movement_no DESC"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        let movements: Vec<CrateMovement> = rows
            .into_iter()
            .map(|r| CrateMovement {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                movement_no: r.get("movement_no"),
                movement_prefix: r.get("movement_prefix"),
                movement_date: r.get("movement_date"),
                party_id: r.get("party_id"),
                party_name: r.get("party_name_snap"),
                crate_type_id: r.get("crate_type_id"),
                crate_type_name: r.get("crate_type_name"),
                movement_type: CrateMovementType::from_db(
                    r.get::<String, _>("movement_type").as_str(),
                ),
                quantity: r.get("quantity"),
                deposit_rate: r.get("deposit_rate"),
                trade_id: r.get("trade_id"),
                notes: r.get("notes"),
                status: CrateMovementStatus::from_db(r.get::<String, _>("status").as_str()),
                void_reason: r.get("void_reason"),
                created_by: r.get("created_by"),
                workstation: r.get("workstation"),
                created_at: r.get("created_at"),
            })
            .collect();

        let balances = compute_party_crate_balances(&movements, &crate_types, &party_types);
        let summary = summarize_crates(&balances, &movements, today);

        Ok(CrateSnapshot {
            crate_types,
            movements,
            balances,
            summary,
        })
    }

    pub async fn fetch_crate_types(&self) -> Result<Vec<CrateType>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, code, name, deposit_rate, is_active
               FROM crate_types
               WHERE firm_id = $1 AND is_active = TRUE
               ORDER BY lower(name)"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| CrateType {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                code: r.get("code"),
                name: r.get("name"),
                deposit_rate: r.get("deposit_rate"),
                is_active: r.get("is_active"),
            })
            .collect())
    }

    pub async fn create_crate_type(&self, req: CrateTypeFormRequest) -> Result<CrateType, DbError> {
        let code = req.code.trim().to_uppercase();
        let name = req.name.trim();
        if code.is_empty() || name.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "crate type code and name",
            )));
        }
        let id = Uuid::new_v4();
        let rate = req.deposit_rate.max(Decimal::ZERO).round_dp(2);
        sqlx::query(
            r#"INSERT INTO crate_types (id, firm_id, code, name, deposit_rate)
               VALUES ($1, $2, $3, $4, $5)
               ON CONFLICT (firm_id, code) DO UPDATE
                 SET name = EXCLUDED.name, deposit_rate = EXCLUDED.deposit_rate, is_active = TRUE
               RETURNING id"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(&code)
        .bind(name)
        .bind(rate)
        .fetch_one(&self.pool)
        .await
        .map(|row| CrateType {
            id: row.get("id"),
            firm_id: self.firm_id,
            code,
            name: name.to_string(),
            deposit_rate: rate,
            is_active: true,
        })
        .map_err(DbError::Sqlx)
    }

    pub async fn post_crate_movement(
        &self,
        req: NewCrateMovementRequest,
    ) -> Result<CrateMovement, DbError> {
        if req.quantity <= 0 {
            return Err(DbError::Core(counts_core::CoreError::NonPositiveAmount));
        }

        let mut tx = self.pool.begin().await?;
        self.assert_date_in_open_fy(&mut tx, req.movement_date)
            .await?;
        self.advisory_lock_seq(&mut tx, "crate:CR").await?;
        let next_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(movement_no), 0) + 1
               FROM crate_movements
               WHERE firm_id = $1 AND movement_prefix = 'CR'"#,
        )
        .bind(self.firm_id)
        .fetch_one(&mut *tx)
        .await?;

        let id = Uuid::new_v4();
        let now = Utc::now();
        let rate = req.deposit_rate.max(Decimal::ZERO).round_dp(2);
        sqlx::query(
            r#"INSERT INTO crate_movements (
                   id, firm_id, movement_no, movement_prefix, movement_date,
                   party_id, party_name_snap, crate_type_id, crate_type_name,
                   movement_type, quantity, deposit_rate, trade_id, notes,
                   status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, 'CR', $4,
                   $5, $6, $7, $8,
                   $9, $10, $11, $12, $13,
                   'posted', $14, $15, $16
               )"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(next_no)
        .bind(req.movement_date)
        .bind(req.party_id)
        .bind(&req.party_name)
        .bind(req.crate_type_id)
        .bind(&req.crate_type_name)
        .bind(req.movement_type.as_str())
        .bind(req.quantity)
        .bind(rate)
        .bind(req.trade_id)
        .bind(req.notes.trim())
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'crate_movement', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(serde_json::json!({
            "movement_no": format!("CR-{next_no:05}"),
            "type": req.movement_type.as_str(),
            "qty": req.quantity,
            "crate": req.crate_type_name,
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(CrateMovement {
            id,
            firm_id: self.firm_id,
            movement_no: next_no,
            movement_prefix: "CR".to_string(),
            movement_date: req.movement_date,
            party_id: req.party_id,
            party_name: req.party_name,
            crate_type_id: req.crate_type_id,
            crate_type_name: req.crate_type_name,
            movement_type: req.movement_type,
            quantity: req.quantity,
            deposit_rate: rate,
            trade_id: req.trade_id,
            notes: req.notes.trim().to_string(),
            status: CrateMovementStatus::Posted,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: now,
        })
    }

    pub async fn void_crate_movement(
        &self,
        movement_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let Some(m_date) = sqlx::query_scalar::<_, NaiveDate>(
            r#"SELECT movement_date FROM crate_movements WHERE id = $1 AND firm_id = $2 AND status = 'posted'"#,
        )
        .bind(movement_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Err(DbError::NotFound("Posted crate movement not found".into()));
        };
        self.assert_date_in_open_fy(&mut tx, m_date).await?;

        let res = sqlx::query(
            r#"UPDATE crate_movements SET status = 'voided', void_reason = $3
               WHERE id = $1 AND firm_id = $2 AND status = 'posted'"#,
        )
        .bind(movement_id)
        .bind(self.firm_id)
        .bind(reason.trim())
        .execute(&mut *tx)
        .await?;

        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Posted crate movement not found".into()));
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'crate_movement', $2, 'void', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(movement_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "reason": reason.trim() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

}
