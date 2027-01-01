use super::*;

impl PostgresStore {
    pub async fn load_dispatches_range(
        &self,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<Vec<Dispatch>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, dispatch_no, dispatch_prefix, dispatch_date, vehicle_no,
                      transporter_party_id, transporter_name, driver_name, driver_phone,
                      origin, destination, linked_trade_id, linked_bill_no, pkgs_count,
                      weight_kg, freight_amount, hamali_amount, advance_paid, payment_mode,
                      voucher_id, notes, status, void_reason, created_by, workstation, created_at
               FROM dispatches
               WHERE firm_id = $1 AND dispatch_date BETWEEN $2 AND $3
               ORDER BY dispatch_date DESC, created_at DESC, dispatch_no DESC"#,
        )
        .bind(self.firm_id)
        .bind(from_date)
        .bind(to_date)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| Dispatch {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                dispatch_no: r.get("dispatch_no"),
                dispatch_prefix: r.get("dispatch_prefix"),
                dispatch_date: r.get("dispatch_date"),
                vehicle_no: r.get("vehicle_no"),
                transporter_party_id: r.get("transporter_party_id"),
                transporter_name: r.get("transporter_name"),
                driver_name: r.get("driver_name"),
                driver_phone: r.get("driver_phone"),
                origin: r.get("origin"),
                destination: r.get("destination"),
                linked_trade_id: r.get("linked_trade_id"),
                linked_bill_no: r.get("linked_bill_no"),
                pkgs_count: r.get("pkgs_count"),
                weight_kg: r.get("weight_kg"),
                freight_amount: r.get("freight_amount"),
                hamali_amount: r.get("hamali_amount"),
                advance_paid: r.get("advance_paid"),
                payment_mode: PaymentMode::from_db(r.get::<String, _>("payment_mode").as_str()),
                voucher_id: r.get("voucher_id"),
                notes: r.get("notes"),
                status: DispatchStatus::from_db(r.get::<String, _>("status").as_str()),
                void_reason: r.get("void_reason"),
                created_by: r.get("created_by"),
                workstation: r.get("workstation"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn post_dispatch(&self, req: NewDispatchRequest) -> Result<Dispatch, DbError> {
        let vehicle_no = req.vehicle_no.trim().to_uppercase();
        if vehicle_no.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "vehicle number",
            )));
        }

        let freight = req.freight_amount.max(Decimal::ZERO).round_dp(2);
        let hamali = req.hamali_amount.max(Decimal::ZERO).round_dp(2);
        let advance = req.advance_paid.max(Decimal::ZERO).round_dp(2);
        let weight = req.weight_kg.max(Decimal::ZERO).round_dp(3);
        let pkgs = req.pkgs_count.max(0);

        let should_post_voucher =
            req.post_to_ledger && (freight > Decimal::ZERO || hamali > Decimal::ZERO || advance > Decimal::ZERO);

        let (voucher_id, entries, total_voucher_amt) = if should_post_voucher {
            let accounts = self.fetch_accounts().await?;
            let find = |st: AccountSubtype| -> Result<Uuid, DbError> {
                accounts
                    .iter()
                    .find(|a| a.subtype == st)
                    .map(|a| a.id)
                    .ok_or_else(|| {
                        DbError::NotFound(format!("Required system account '{st:?}' missing."))
                    })
            };
            let freight_acc = find(AccountSubtype::Freight)?;
            let hamali_acc = find(AccountSubtype::HamaliExpense)?;
            let cash_subtype = match req.payment_mode {
                PaymentMode::Upi => AccountSubtype::Upi,
                PaymentMode::BankTransfer | PaymentMode::Cheque => AccountSubtype::Bank,
                PaymentMode::Cash | PaymentMode::Mixed => AccountSubtype::Cash,
            };
            let cash_acc = find(cash_subtype).or_else(|_| find(AccountSubtype::Cash))?;
            let pay_acc = find(AccountSubtype::Payable)?;

            let vid = Uuid::new_v4();
            let (entries, total) =
                build_dispatch_entries(vid, &req, freight_acc, hamali_acc, cash_acc, pay_acc)?;
            if entries.is_empty() {
                (None, Vec::new(), Decimal::ZERO)
            } else {
                (Some(vid), entries, total)
            }
        } else {
            (None, Vec::new(), Decimal::ZERO)
        };

        let mut tx = self.pool.begin().await?;
        self.assert_date_in_open_fy(&mut tx, req.dispatch_date)
            .await?;
        self.advisory_lock_seq(&mut tx, "dispatch:LR").await?;
        if voucher_id.is_some() {
            self.advisory_lock_seq(&mut tx, "voucher:LR").await?;
        }
        let next_no: i64 = sqlx::query_scalar(
            r#"SELECT COALESCE(MAX(dispatch_no), 0) + 1
               FROM dispatches
               WHERE firm_id = $1 AND dispatch_prefix = 'LR'"#,
        )
        .bind(self.firm_id)
        .fetch_one(&mut *tx)
        .await?;

        let now = Utc::now();
        if let Some(vid) = voucher_id {
            let next_vno: i64 = sqlx::query_scalar(
                r#"SELECT COALESCE(MAX(voucher_no), 0) + 1
                   FROM vouchers
                   WHERE firm_id = $1 AND voucher_prefix = 'LR'"#,
            )
            .bind(self.firm_id)
            .fetch_one(&mut *tx)
            .await?;
            let narration = format!(
                "LR-{next_no:05} · Vehicle {vehicle_no} ({} -> {})",
                req.origin.trim(),
                req.destination.trim()
            );
            sqlx::query(
                r#"INSERT INTO vouchers (
                       id, firm_id, voucher_no, voucher_prefix, voucher_date, voucher_type,
                       payment_mode, party_id, party_name_snap, amount, reference_no,
                       narration, notes, status, created_by, workstation, created_at
                   ) VALUES (
                       $1, $2, $3, 'LR', $4, 'journal',
                       $5, $6, $7, $8, $9,
                       $10, $11, 'posted', $12, $13, $14
                   )"#,
            )
            .bind(vid)
            .bind(self.firm_id)
            .bind(next_vno)
            .bind(req.dispatch_date)
            .bind(req.payment_mode.as_str())
            .bind(req.transporter_party_id)
            .bind(req.transporter_name.as_deref())
            .bind(total_voucher_amt)
            .bind(Some(vehicle_no.as_str()))
            .bind(&narration)
            .bind(req.notes.trim())
            .bind(&req.created_by)
            .bind(req.workstation.as_deref())
            .bind(now)
            .execute(&mut *tx)
            .await?;

            for entry in &entries {
                sqlx::query(
                    r#"INSERT INTO voucher_entries (id, voucher_id, line_no, account_id, party_id, debit, credit, memo)
                       VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#,
                )
                .bind(entry.id)
                .bind(vid)
                .bind(entry.line_no)
                .bind(entry.account_id)
                .bind(entry.party_id)
                .bind(entry.debit)
                .bind(entry.credit)
                .bind(entry.memo.as_deref())
                .execute(&mut *tx)
                .await?;
            }
        }

        let id = Uuid::new_v4();
        let driver_name = req.driver_name.trim().to_string();
        let driver_phone = req.driver_phone.trim().to_string();
        let origin = req.origin.trim().to_string();
        let destination = req.destination.trim().to_string();
        let notes = req.notes.trim().to_string();

        sqlx::query(
            r#"INSERT INTO dispatches (
                   id, firm_id, dispatch_no, dispatch_prefix, dispatch_date, vehicle_no,
                   transporter_party_id, transporter_name, driver_name, driver_phone,
                   origin, destination, linked_trade_id, linked_bill_no, pkgs_count,
                   weight_kg, freight_amount, hamali_amount, advance_paid, payment_mode,
                   voucher_id, notes, status, created_by, workstation, created_at
               ) VALUES (
                   $1, $2, $3, 'LR', $4, $5,
                   $6, $7, $8, $9,
                   $10, $11, $12, $13, $14,
                   $15, $16, $17, $18, $19,
                   $20, $21, 'dispatched', $22, $23, $24
               )"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(next_no)
        .bind(req.dispatch_date)
        .bind(&vehicle_no)
        .bind(req.transporter_party_id)
        .bind(req.transporter_name.as_deref())
        .bind(&driver_name)
        .bind(&driver_phone)
        .bind(&origin)
        .bind(&destination)
        .bind(req.linked_trade_id)
        .bind(req.linked_bill_no.as_deref())
        .bind(pkgs)
        .bind(weight)
        .bind(freight)
        .bind(hamali)
        .bind(advance)
        .bind(req.payment_mode.as_str())
        .bind(voucher_id)
        .bind(&notes)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(now)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'dispatch', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(&req.created_by)
        .bind(req.workstation.as_deref())
        .bind(serde_json::json!({
            "dispatch_no": format!("LR-{next_no:05}"),
            "vehicle_no": vehicle_no,
            "freight": freight.to_string(),
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Dispatch {
            id,
            firm_id: self.firm_id,
            dispatch_no: next_no,
            dispatch_prefix: "LR".to_string(),
            dispatch_date: req.dispatch_date,
            vehicle_no,
            transporter_party_id: req.transporter_party_id,
            transporter_name: req.transporter_name,
            driver_name,
            driver_phone,
            origin,
            destination,
            linked_trade_id: req.linked_trade_id,
            linked_bill_no: req.linked_bill_no,
            pkgs_count: pkgs,
            weight_kg: weight,
            freight_amount: freight,
            hamali_amount: hamali,
            advance_paid: advance,
            payment_mode: req.payment_mode,
            voucher_id,
            notes,
            status: DispatchStatus::Dispatched,
            void_reason: None,
            created_by: req.created_by,
            workstation: req.workstation,
            created_at: now,
        })
    }

    pub async fn update_dispatch_status(
        &self,
        dispatch_id: Uuid,
        status: DispatchStatus,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        if status == DispatchStatus::Voided {
            return self
                .void_dispatch(dispatch_id, "Marked voided", actor, workstation)
                .await;
        }
        let mut tx = self.pool.begin().await?;
        let res = sqlx::query(
            r#"UPDATE dispatches SET status = $3
               WHERE id = $1 AND firm_id = $2 AND status <> 'voided'"#,
        )
        .bind(dispatch_id)
        .bind(self.firm_id)
        .bind(status.as_str())
        .execute(&mut *tx)
        .await?;
        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Active dispatch not found".into()));
        }
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'dispatch', $2, 'status', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(dispatch_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "status": status.as_str() }))
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn void_dispatch(
        &self,
        dispatch_id: Uuid,
        reason: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let Some(d_date) = sqlx::query_scalar::<_, NaiveDate>(
            r#"SELECT dispatch_date FROM dispatches WHERE id = $1 AND firm_id = $2 AND status <> 'voided'"#,
        )
        .bind(dispatch_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        else {
            return Err(DbError::NotFound("Active dispatch not found".into()));
        };
        self.assert_date_in_open_fy(&mut tx, d_date).await?;

        let row: Option<Option<Uuid>> = sqlx::query_scalar(
            r#"UPDATE dispatches
               SET status = 'voided', void_reason = $3
               WHERE id = $1 AND firm_id = $2 AND status <> 'voided'
               RETURNING voucher_id"#,
        )
        .bind(dispatch_id)
        .bind(self.firm_id)
        .bind(reason.trim())
        .fetch_optional(&mut *tx)
        .await?;

        let Some(maybe_vid) = row else {
            return Err(DbError::NotFound("Active dispatch not found".into()));
        };

        if let Some(vid) = maybe_vid {
            sqlx::query(
                r#"UPDATE vouchers SET status = 'voided', void_reason = $3, updated_at = now()
                   WHERE id = $1 AND firm_id = $2"#,
            )
            .bind(vid)
            .bind(self.firm_id)
            .bind(reason.trim())
            .execute(&mut *tx)
            .await?;
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'dispatch', $2, 'void', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(dispatch_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "reason": reason.trim() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

}
