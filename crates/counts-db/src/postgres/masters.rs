use super::*;

impl PostgresStore {
    pub async fn list_commodities(&self, include_archived: bool) -> Result<Vec<Commodity>, DbError> {
        let rows = if include_archived {
            sqlx::query(
                r#"SELECT id, firm_id, code, name, unit, default_rate, hsn_code, gst_rate_pct, notes, is_active
                   FROM commodities
                   WHERE firm_id = $1
                   ORDER BY is_active DESC, lower(name)"#,
            )
            .bind(self.firm_id)
            .fetch_all(&self.pool)
            .await?
        } else {
            sqlx::query(
                r#"SELECT id, firm_id, code, name, unit, default_rate, hsn_code, gst_rate_pct, notes, is_active
                   FROM commodities
                   WHERE firm_id = $1 AND is_active = TRUE
                   ORDER BY lower(name)"#,
            )
            .bind(self.firm_id)
            .fetch_all(&self.pool)
            .await?
        };

        Ok(rows
            .into_iter()
            .map(|r| Commodity {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                code: r.get("code"),
                name: r.get("name"),
                unit: CommodityUnit::from_db(r.get::<String, _>("unit").as_str()),
                default_rate: r.get("default_rate"),
                hsn_code: r.get("hsn_code"),
                gst_rate_pct: r.get("gst_rate_pct"),
                notes: r.get("notes"),
                is_active: r.get("is_active"),
            })
            .collect())
    }

    pub async fn upsert_commodity(
        &self,
        commodity_id: Option<Uuid>,
        req: CommodityFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<Commodity, DbError> {
        let name = req.name.trim();
        if name.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "fruit name",
            )));
        }
        let code = req
            .code
            .map(|s| s.trim().to_uppercase())
            .filter(|s| !s.is_empty());
        let default_rate = req.default_rate.max(Decimal::ZERO).round_dp(2);
        let gst_rate = req.gst_rate_pct.max(Decimal::ZERO).round_dp(2);
        let hsn = req
            .hsn_code
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let notes = req
            .notes
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let (id, action, is_active) = match commodity_id {
            None => {
                let id = Uuid::new_v4();
                sqlx::query(
                    r#"INSERT INTO commodities (
                           id, firm_id, code, name, unit, default_rate, hsn_code, gst_rate_pct, notes, is_active
                       )
                       VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, TRUE)"#,
                )
                .bind(id)
                .bind(self.firm_id)
                .bind(&code)
                .bind(name)
                .bind(req.unit.as_str())
                .bind(default_rate)
                .bind(&hsn)
                .bind(gst_rate)
                .bind(&notes)
                .execute(&self.pool)
                .await?;
                (id, "create", true)
            }
            Some(id) => {
                let active: Option<bool> = sqlx::query_scalar(
                    r#"UPDATE commodities
                       SET code = $3, name = $4, unit = $5, default_rate = $6, hsn_code = $7,
                           gst_rate_pct = $8, notes = $9
                       WHERE firm_id = $1 AND id = $2
                       RETURNING is_active"#,
                )
                .bind(self.firm_id)
                .bind(id)
                .bind(&code)
                .bind(name)
                .bind(req.unit.as_str())
                .bind(default_rate)
                .bind(&hsn)
                .bind(gst_rate)
                .bind(&notes)
                .fetch_optional(&self.pool)
                .await?;
                let is_active =
                    active.ok_or_else(|| DbError::NotFound("Fruit not found".into()))?;
                (id, "update", is_active)
            }
        };

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'commodity', $2, $3, $4, $5, $6)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(action)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "name": name, "code": code, "unit": req.unit.as_str() }))
        .execute(&self.pool)
        .await?;

        Ok(Commodity {
            id,
            firm_id: self.firm_id,
            code,
            name: name.to_string(),
            unit: req.unit,
            default_rate,
            hsn_code: hsn,
            gst_rate_pct: gst_rate,
            notes,
            is_active,
        })
    }

    pub async fn set_commodity_active(
        &self,
        commodity_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let res = sqlx::query(
            "UPDATE commodities SET is_active = $3 WHERE firm_id = $1 AND id = $2",
        )
        .bind(self.firm_id)
        .bind(commodity_id)
        .bind(active)
        .execute(&self.pool)
        .await?;
        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Fruit not found".into()));
        }
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'commodity', $2, $3, $4, $5, $6)"#,
        )
        .bind(self.firm_id)
        .bind(commodity_id)
        .bind(if active { "restore" } else { "archive" })
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "is_active": active }))
        .execute(&self.pool)
        .await?;
        Ok(())
    }


    pub async fn fetch_parties(&self) -> Result<Vec<Party>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, code, name, party_type, village_or_city, phone, gstin,
                      opening_balance, opening_side, credit_limit, notes, is_active, created_at
               FROM parties
               WHERE firm_id = $1 AND is_active = TRUE
               ORDER BY lower(name)"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows.iter().map(party_from_row).collect())
    }

    pub async fn fetch_party_summaries(
        &self,
        include_archived: bool,
    ) -> Result<Vec<PartyBalanceSummary>, DbError> {
        let rows = sqlx::query(
            r#"SELECT p.id, p.firm_id, p.code, p.name, p.party_type, p.village_or_city, p.phone,
                      p.gstin, p.opening_balance, p.opening_side, p.credit_limit, p.notes,
                      p.is_active, p.created_at,
                      COALESCE(SUM(ve.debit) FILTER (WHERE v.status = 'posted'), 0) AS total_debit,
                      COALESCE(SUM(ve.credit) FILTER (WHERE v.status = 'posted'), 0) AS total_credit,
                      COUNT(DISTINCT v.id) FILTER (WHERE v.status = 'posted') AS entry_count
               FROM parties p
               LEFT JOIN voucher_entries ve ON ve.party_id = p.id
               LEFT JOIN vouchers v ON v.id = ve.voucher_id AND v.firm_id = p.firm_id
               WHERE p.firm_id = $1 AND ($2 OR p.is_active = TRUE)
               GROUP BY p.id
               ORDER BY p.is_active DESC, lower(p.name)"#,
        )
        .bind(self.firm_id)
        .bind(include_archived)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| {
                let party = party_from_row(&r);
                let total_debit: Decimal = r.get("total_debit");
                let total_credit: Decimal = r.get("total_credit");
                let entry_count: i64 = r.get("entry_count");
                PartyBalanceSummary::from_totals(
                    party,
                    total_debit,
                    total_credit,
                    entry_count.max(0) as usize,
                )
            })
            .collect())
    }

    pub async fn fetch_party_by_id(&self, party_id: Uuid) -> Result<Party, DbError> {
        let row = sqlx::query(
            r#"SELECT id, firm_id, code, name, party_type, village_or_city, phone, gstin,
                      opening_balance, opening_side, credit_limit, notes, is_active, created_at
               FROM parties
               WHERE id = $1 AND firm_id = $2"#,
        )
        .bind(party_id)
        .bind(self.firm_id)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DbError::NotFound("Party not found".into()))?;
        Ok(party_from_row(&row))
    }

    pub async fn load_party_statement(
        &self,
        party_id: Uuid,
        from_date: NaiveDate,
        to_date: NaiveDate,
    ) -> Result<PartyStatement, DbError> {
        let party = self.fetch_party_by_id(party_id).await?;
        let base_opening = signed_amount(party.opening_balance, party.opening_side);

        let prior_net: Decimal = sqlx::query_scalar(
            r#"SELECT COALESCE(SUM(ve.debit - ve.credit), 0)
               FROM voucher_entries ve
               INNER JOIN vouchers v ON v.id = ve.voucher_id
               WHERE v.firm_id = $1
                 AND v.status = 'posted'
                 AND ve.party_id = $2
                 AND v.voucher_date < $3"#,
        )
        .bind(self.firm_id)
        .bind(party_id)
        .bind(from_date)
        .fetch_one(&self.pool)
        .await?;

        let rows = sqlx::query(
            r#"SELECT v.id, v.voucher_date, v.voucher_prefix, v.voucher_no, v.voucher_type,
                      v.payment_mode, v.reference_no, v.narration, v.notes, v.status,
                      ve.debit, ve.credit
               FROM voucher_entries ve
               INNER JOIN vouchers v ON v.id = ve.voucher_id
               WHERE v.firm_id = $1
                 AND ve.party_id = $2
                 AND v.voucher_date >= $3
                 AND v.voucher_date <= $4
               ORDER BY v.voucher_date ASC, v.created_at ASC, v.voucher_no ASC, ve.line_no ASC"#,
        )
        .bind(self.firm_id)
        .bind(party_id)
        .bind(from_date)
        .bind(to_date)
        .fetch_all(&self.pool)
        .await?;

        let voucher_ids: Vec<Uuid> = rows.iter().map(|r| r.get::<Uuid, _>("id")).collect();
        let mut trade_details_by_voucher: HashMap<Uuid, TradeLedgerDetail> = HashMap::new();
        if !voucher_ids.is_empty() {
            let trade_rows = sqlx::query(
                r#"SELECT id, voucher_id, bill_prefix, bill_no, trade_mode, notes
                   FROM trades
                   WHERE firm_id = $1 AND voucher_id = ANY($2)"#,
            )
            .bind(self.firm_id)
            .bind(&voucher_ids)
            .fetch_all(&self.pool)
            .await?;

            if !trade_rows.is_empty() {
                let trade_ids: Vec<Uuid> =
                    trade_rows.iter().map(|tr| tr.get::<Uuid, _>("id")).collect();

                let line_rows = sqlx::query(
                    r#"SELECT trade_id, commodity_name, lot_no, bags_or_crates, gross_weight,
                              tare_weight, net_weight, rate, amount
                       FROM trade_lines
                       WHERE trade_id = ANY($1)
                       ORDER BY trade_id, line_no"#,
                )
                .bind(&trade_ids)
                .fetch_all(&self.pool)
                .await?;
                let mut lines_by_trade: HashMap<Uuid, Vec<TradeLine>> = HashMap::new();
                for lr in line_rows {
                    let tid: Uuid = lr.get("trade_id");
                    lines_by_trade.entry(tid).or_default().push(TradeLine {
                        commodity_name: lr.get("commodity_name"),
                        lot_no: lr.get("lot_no"),
                        bags_or_crates: lr.get("bags_or_crates"),
                        gross_weight: lr.get("gross_weight"),
                        tare_weight: lr.get("tare_weight"),
                        net_weight: lr.get("net_weight"),
                        rate: lr.get("rate"),
                        amount: lr.get("amount"),
                    });
                }

                let charge_rows = sqlx::query(
                    r#"SELECT trade_id, label, side, amount
                       FROM trade_charges
                       WHERE trade_id = ANY($1)
                       ORDER BY trade_id, id"#,
                )
                .bind(&trade_ids)
                .fetch_all(&self.pool)
                .await?;
                let mut charges_by_trade: HashMap<Uuid, Vec<TradeCharge>> = HashMap::new();
                for cr in charge_rows {
                    let tid: Uuid = cr.get("trade_id");
                    charges_by_trade.entry(tid).or_default().push(TradeCharge {
                        label: cr.get("label"),
                        side: ChargeSide::from_db(cr.get::<String, _>("side").as_str()),
                        amount: cr.get("amount"),
                    });
                }

                for tr in trade_rows {
                    let tid: Uuid = tr.get("id");
                    let vid: Option<Uuid> = tr.get("voucher_id");
                    let Some(vid) = vid else { continue };
                    let bill_prefix: String = tr.get("bill_prefix");
                    let bill_no: i64 = tr.get("bill_no");
                    trade_details_by_voucher.insert(
                        vid,
                        TradeLedgerDetail {
                            trade_mode: TradeMode::from_db(
                                tr.get::<String, _>("trade_mode").as_str(),
                            ),
                            bill_no: format!("{bill_prefix}-{bill_no:05}"),
                            lines: lines_by_trade.remove(&tid).unwrap_or_default(),
                            charges: charges_by_trade.remove(&tid).unwrap_or_default(),
                            notes: tr.get("notes"),
                        },
                    );
                }
            }
        }

        let mut raw_entries = Vec::with_capacity(rows.len());
        for r in rows {
            let vid: Uuid = r.get("id");
            let prefix: String = r.get("voucher_prefix");
            let num: i64 = r.get("voucher_no");
            let trade_details = trade_details_by_voucher.get(&vid).cloned();
            raw_entries.push(RawPartyEntry {
                voucher_id: vid,
                date: r.get("voucher_date"),
                voucher_no: format!("{prefix}-{num:05}"),
                voucher_type: VoucherType::from_db(r.get::<String, _>("voucher_type").as_str()),
                payment_mode: PaymentMode::from_db(r.get::<String, _>("payment_mode").as_str()),
                reference_no: r.get("reference_no"),
                narration: r.get("narration"),
                notes: r.get("notes"),
                trade_details,
                debit: r.get("debit"),
                credit: r.get("credit"),
                status: VoucherStatus::from_db(r.get::<String, _>("status").as_str()),
            });
        }

        Ok(build_party_statement(
            party,
            from_date,
            to_date,
            base_opening + prior_net,
            raw_entries,
        ))
    }

    pub async fn create_party(&self, req: NewPartyRequest) -> Result<Party, DbError> {
        self.upsert_party(
            None,
            PartyFormRequest {
                code: req.code,
                name: req.name,
                party_type: req.party_type,
                village_or_city: req.village_or_city,
                phone: req.phone,
                gstin: req.gstin,
                opening_balance: Decimal::ZERO,
                opening_side: BalanceSide::Dr,
                credit_limit: None,
                notes: None,
            },
            "system",
            None,
        )
        .await
    }

    pub async fn upsert_party(
        &self,
        party_id: Option<Uuid>,
        req: PartyFormRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<Party, DbError> {
        let name = req.name.trim();
        if name.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "party name",
            )));
        }
        let code = req
            .code
            .as_deref()
            .map(|c| c.trim().to_uppercase())
            .filter(|c| !c.is_empty());

        let mut tx = self.pool.begin().await?;
        let (id, action, created_at) = match party_id {
            None => {
                let id = Uuid::new_v4();
                let now = Utc::now();
                sqlx::query(
                    r#"INSERT INTO parties (
                           id, firm_id, code, name, party_type, village_or_city, phone, gstin,
                           opening_balance, opening_side, credit_limit, notes, created_at
                       ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13)"#,
                )
                .bind(id)
                .bind(self.firm_id)
                .bind(code.as_deref())
                .bind(name)
                .bind(req.party_type.as_str())
                .bind(req.village_or_city.as_deref())
                .bind(req.phone.as_deref())
                .bind(req.gstin.as_deref())
                .bind(req.opening_balance.abs().round_dp(2))
                .bind(req.opening_side.as_str())
                .bind(req.credit_limit.map(|d| d.abs().round_dp(2)))
                .bind(req.notes.as_deref())
                .bind(now)
                .execute(&mut *tx)
                .await?;
                (id, "create", now)
            }
            Some(existing_id) => {
                let row = sqlx::query(
                    r#"UPDATE parties
                       SET code = $3, name = $4, party_type = $5, village_or_city = $6, phone = $7,
                           gstin = $8, opening_balance = $9, opening_side = $10,
                           credit_limit = $11, notes = $12, updated_at = now()
                       WHERE id = $1 AND firm_id = $2
                       RETURNING created_at"#,
                )
                .bind(existing_id)
                .bind(self.firm_id)
                .bind(code.as_deref())
                .bind(name)
                .bind(req.party_type.as_str())
                .bind(req.village_or_city.as_deref())
                .bind(req.phone.as_deref())
                .bind(req.gstin.as_deref())
                .bind(req.opening_balance.abs().round_dp(2))
                .bind(req.opening_side.as_str())
                .bind(req.credit_limit.map(|d| d.abs().round_dp(2)))
                .bind(req.notes.as_deref())
                .fetch_optional(&mut *tx)
                .await?
                .ok_or_else(|| DbError::NotFound("Party not found".into()))?;
                (existing_id, "update", row.get("created_at"))
            }
        };

        self.sync_control_account_openings(&mut tx).await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'party', $2, $3, $4, $5, $6)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(action)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "code": code, "name": name, "type": req.party_type.as_str() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(Party {
            id,
            firm_id: self.firm_id,
            code,
            name: name.to_string(),
            party_type: req.party_type,
            village_or_city: req.village_or_city,
            phone: req.phone,
            gstin: req.gstin,
            opening_balance: req.opening_balance.abs().round_dp(2),
            opening_side: req.opening_side,
            credit_limit: req.credit_limit.map(|d| d.abs().round_dp(2)),
            notes: req.notes,
            is_active: true,
            created_at,
        })
    }

    pub async fn set_party_active(
        &self,
        party_id: Uuid,
        active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let res = sqlx::query(
            r#"UPDATE parties SET is_active = $3, updated_at = now()
               WHERE id = $1 AND firm_id = $2"#,
        )
        .bind(party_id)
        .bind(self.firm_id)
        .bind(active)
        .execute(&mut *tx)
        .await?;

        if res.rows_affected() == 0 {
            return Err(DbError::NotFound("Party not found".into()));
        }

        let action = if active { "restore" } else { "archive" };
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'party', $2, $3, $4, $5, '{}'::jsonb)"#,
        )
        .bind(self.firm_id)
        .bind(party_id)
        .bind(action)
        .bind(actor)
        .bind(workstation)
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    async fn sync_control_account_openings(
        &self,
        tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    ) -> Result<(), DbError> {
        let rows = sqlx::query(
            r#"SELECT party_type, opening_balance, opening_side
               FROM parties
               WHERE firm_id = $1"#,
        )
        .bind(self.firm_id)
        .fetch_all(&mut **tx)
        .await?;

        let mut recv_net = Decimal::ZERO;
        let mut pay_net = Decimal::ZERO;
        for r in rows {
            let ptype = PartyType::from_db(r.get::<String, _>("party_type").as_str());
            let bal: Decimal = r.get("opening_balance");
            let side = BalanceSide::from_db(r.get::<String, _>("opening_side").as_str());
            let signed = signed_amount(bal, side);
            if matches!(ptype, PartyType::Buyer | PartyType::Customer | PartyType::Trader) {
                recv_net += signed;
            } else {
                pay_net += signed;
            }
        }

        for (subtype, net) in [("receivable", recv_net), ("payable", pay_net)] {
            let abs_val = net.abs().round_dp(2);
            let side = if net >= Decimal::ZERO { "dr" } else { "cr" };
            sqlx::query(
                r#"UPDATE accounts
                   SET opening_balance = $3, opening_side = $4
                   WHERE firm_id = $1 AND subtype = $2"#,
            )
            .bind(self.firm_id)
            .bind(subtype)
            .bind(abs_val)
            .bind(side)
            .execute(&mut **tx)
            .await?;
        }
        Ok(())
    }

    pub async fn list_narration_presets(&self) -> Result<Vec<String>, DbError> {
        let rows: Vec<String> = sqlx::query_scalar(
            "SELECT text FROM narration_presets WHERE firm_id = $1 ORDER BY lower(text) ASC",
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;
        Ok(rows)
    }

    pub async fn import_bulk_csv(
        &self,
        rows: &[counts_core::BulkImportRow],
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<BulkImportSummary, DbError> {
        use counts_core::BulkImportKind;

        let mut summary = BulkImportSummary::default();
        let mut tx = self.pool.begin().await?;
        let mut auto_acc_seq = 5300i32;

        for r in rows {
            let name = r.name.trim();
            if name.is_empty() {
                continue;
            }
            let code = r.code.as_deref().map(str::trim).filter(|s| !s.is_empty());
            let notes = r.notes.as_deref().map(str::trim).filter(|s| !s.is_empty());
            let phone = r.phone.as_deref().map(str::trim).filter(|s| !s.is_empty());
            let city = r.city.as_deref().map(str::trim).filter(|s| !s.is_empty());

            match r.kind {
                BulkImportKind::Fruit => {
                    let unit = CommodityUnit::from_db(r.unit_or_side.trim());
                    sqlx::query(
                        r#"INSERT INTO commodities (firm_id, code, name, unit, default_rate, notes, is_active)
                           VALUES ($1, $2, $3, $4, $5, $6, TRUE)
                           ON CONFLICT (firm_id, name) DO UPDATE
                           SET code = COALESCE(EXCLUDED.code, commodities.code),
                               unit = EXCLUDED.unit,
                               default_rate = EXCLUDED.default_rate,
                               notes = COALESCE(EXCLUDED.notes, commodities.notes),
                               is_active = TRUE"#,
                    )
                    .bind(self.firm_id)
                    .bind(code)
                    .bind(name)
                    .bind(unit.as_str())
                    .bind(r.rate_or_opening.abs().round_dp(2))
                    .bind(notes)
                    .execute(&mut *tx)
                    .await?;
                    summary.fruits += 1;
                }
                BulkImportKind::Customer | BulkImportKind::Supplier | BulkImportKind::Transporter => {
                    let ptype = match r.kind {
                        BulkImportKind::Customer => PartyType::Customer,
                        BulkImportKind::Supplier => PartyType::Supplier,
                        BulkImportKind::Transporter => PartyType::Transporter,
                        _ => PartyType::Other,
                    };
                    let side = if r.unit_or_side.trim().eq_ignore_ascii_case("cr") {
                        BalanceSide::Cr
                    } else if r.unit_or_side.trim().eq_ignore_ascii_case("dr")
                        || ptype == PartyType::Customer
                    {
                        BalanceSide::Dr
                    } else {
                        BalanceSide::Cr
                    };
                    let existing_id: Option<Uuid> = sqlx::query_scalar(
                        "SELECT id FROM parties WHERE firm_id = $1 AND lower(name) = lower($2) LIMIT 1",
                    )
                    .bind(self.firm_id)
                    .bind(name)
                    .fetch_optional(&mut *tx)
                    .await?;

                    if let Some(pid) = existing_id {
                        sqlx::query(
                            r#"UPDATE parties
                               SET code = COALESCE($3, code),
                                   party_type = $4,
                                   village_or_city = COALESCE($5, village_or_city),
                                   phone = COALESCE($6, phone),
                                   opening_balance = $7,
                                   opening_side = $8,
                                   credit_limit = COALESCE($9, credit_limit),
                                   notes = COALESCE($10, notes),
                                   is_active = TRUE,
                                   updated_at = now()
                               WHERE id = $1 AND firm_id = $2"#,
                        )
                        .bind(pid)
                        .bind(self.firm_id)
                        .bind(code)
                        .bind(ptype.as_str())
                        .bind(city)
                        .bind(phone)
                        .bind(r.rate_or_opening.abs().round_dp(2))
                        .bind(side.as_str())
                        .bind(r.credit_limit.map(|d| d.abs().round_dp(2)))
                        .bind(notes)
                        .execute(&mut *tx)
                        .await?;
                    } else {
                        sqlx::query(
                            r#"INSERT INTO parties (
                                   id, firm_id, code, name, party_type, village_or_city, phone,
                                   opening_balance, opening_side, credit_limit, notes
                               ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)"#,
                        )
                        .bind(Uuid::new_v4())
                        .bind(self.firm_id)
                        .bind(code)
                        .bind(name)
                        .bind(ptype.as_str())
                        .bind(city)
                        .bind(phone)
                        .bind(r.rate_or_opening.abs().round_dp(2))
                        .bind(side.as_str())
                        .bind(r.credit_limit.map(|d| d.abs().round_dp(2)))
                        .bind(notes)
                        .execute(&mut *tx)
                        .await?;
                    }
                    summary.parties += 1;
                }
                BulkImportKind::DirectExpense | BulkImportKind::IndirectExpense => {
                    let subtype = if r.kind == BulkImportKind::DirectExpense {
                        "hamali_expense"
                    } else {
                        "general"
                    };
                    let acc_code = match code {
                        Some(c) => c.to_string(),
                        None => {
                            auto_acc_seq += 1;
                            auto_acc_seq.to_string()
                        }
                    };
                    sqlx::query(
                        r#"INSERT INTO accounts (firm_id, code, name, account_type, subtype, opening_balance, opening_side, is_system)
                           VALUES ($1, $2, $3, 'expense', $4, $5, 'dr', FALSE)
                           ON CONFLICT (firm_id, code) DO NOTHING"#,
                    )
                    .bind(self.firm_id)
                    .bind(&acc_code)
                    .bind(name)
                    .bind(subtype)
                    .bind(r.rate_or_opening.abs().round_dp(2))
                    .execute(&mut *tx)
                    .await?;

                    let existing_party: Option<Uuid> = sqlx::query_scalar(
                        "SELECT id FROM parties WHERE firm_id = $1 AND lower(name) = lower($2) LIMIT 1",
                    )
                    .bind(self.firm_id)
                    .bind(name)
                    .fetch_optional(&mut *tx)
                    .await?;
                    if existing_party.is_none() {
                        sqlx::query(
                            r#"INSERT INTO parties (
                                   id, firm_id, code, name, party_type, opening_balance, opening_side, notes
                               ) VALUES ($1, $2, $3, $4, 'expenses', $5, 'dr', $6)"#,
                        )
                        .bind(Uuid::new_v4())
                        .bind(self.firm_id)
                        .bind(code)
                        .bind(name)
                        .bind(r.rate_or_opening.abs().round_dp(2))
                        .bind(notes)
                        .execute(&mut *tx)
                        .await?;
                    }
                    summary.expenses += 1;
                }
                BulkImportKind::Narration => {
                    sqlx::query(
                        r#"INSERT INTO narration_presets (id, firm_id, kind, text)
                           VALUES ($1, $2, 'all', $3)
                           ON CONFLICT (firm_id, text) DO NOTHING"#,
                    )
                    .bind(Uuid::new_v4())
                    .bind(self.firm_id)
                    .bind(name)
                    .execute(&mut *tx)
                    .await?;
                    summary.narrations += 1;
                }
            }
        }

        self.sync_control_account_openings(&mut tx).await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'masters', NULL, 'bulk_import', $2, $3, $4)"#,
        )
        .bind(self.firm_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({
            "fruits": summary.fruits,
            "parties": summary.parties,
            "expenses": summary.expenses,
            "narrations": summary.narrations,
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(summary)
    }
}

#[derive(Debug, Clone, Default)]
pub struct BulkImportSummary {
    pub fruits: usize,
    pub parties: usize,
    pub expenses: usize,
    pub narrations: usize,
}
