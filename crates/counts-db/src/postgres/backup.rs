use super::*;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountsBackupBundle {
    pub format_version: u32,
    pub exported_at: DateTime<Utc>,
    pub firm_id: Uuid,
    pub firm_name: String,
    pub firm: Value,
    pub financial_years: Value,
    pub users: Value,
    pub parties: Value,
    pub accounts: Value,
    pub commodities: Value,
    pub crate_types: Value,
    pub vouchers: Value,
    pub voucher_entries: Value,
    pub trades: Value,
    pub trade_lines: Value,
    pub trade_charges: Value,
    pub voucher_bill_allocations: Value,
    pub crate_movements: Value,
    pub credit_notes: Value,
    pub dispatches: Value,
}

#[derive(Debug, Clone)]
pub struct BackupSummaryInfo {
    pub firm_name: String,
    pub exported_at: DateTime<Utc>,
    pub parties_count: usize,
    pub vouchers_count: usize,
    pub trades_count: usize,
}

pub fn inspect_backup_bytes(bytes: &[u8]) -> Result<BackupSummaryInfo, DbError> {
    let bundle: CountsBackupBundle = serde_json::from_slice(bytes)
        .map_err(|e| DbError::Config(format!("Invalid backup file: {e}")))?;
    if bundle.format_version != 1 {
        return Err(DbError::Config(format!(
            "Unsupported backup format version {}.",
            bundle.format_version
        )));
    }
    let arr_len = |v: &Value| v.as_array().map_or(0, Vec::len);
    Ok(BackupSummaryInfo {
        firm_name: bundle.firm_name,
        exported_at: bundle.exported_at,
        parties_count: arr_len(&bundle.parties),
        vouchers_count: arr_len(&bundle.vouchers),
        trades_count: arr_len(&bundle.trades),
    })
}

impl PostgresStore {
    /// Exports all firm data as a self-contained JSON backup inside a repeatable-read transaction.
    pub async fn export_firm_backup(&self) -> Result<Vec<u8>, DbError> {
        let mut tx = self.pool.begin().await?;
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ READ ONLY")
            .execute(&mut *tx)
            .await?;

        let firm_name: String = sqlx::query_scalar("SELECT name FROM firms WHERE id = $1")
            .bind(self.firm_id)
            .fetch_one(&mut *tx)
            .await?;

        let firm: Value = sqlx::query_scalar(
            "SELECT to_jsonb(f) FROM firms f WHERE id = $1",
        )
        .bind(self.firm_id)
        .fetch_one(&mut *tx)
        .await?;

        let agg_firm = |sql: &'static str| sqlx::query_scalar::<_, Value>(sql).bind(self.firm_id);

        let financial_years = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM financial_years t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let users = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM users t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let parties = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM parties t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let accounts = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM accounts t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let commodities = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM commodities t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let crate_types = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM crate_types t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let vouchers = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM vouchers t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let voucher_entries = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(ve)), '[]'::jsonb) FROM voucher_entries ve INNER JOIN vouchers v ON v.id = ve.voucher_id WHERE v.firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let trades = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM trades t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let trade_lines = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(tl)), '[]'::jsonb) FROM trade_lines tl INNER JOIN trades t ON t.id = tl.trade_id WHERE t.firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let trade_charges = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(tc)), '[]'::jsonb) FROM trade_charges tc INNER JOIN trades t ON t.id = tc.trade_id WHERE t.firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let voucher_bill_allocations = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM voucher_bill_allocations t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let crate_movements = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM crate_movements t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let credit_notes = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM credit_notes t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;
        let dispatches = agg_firm(
            "SELECT COALESCE(jsonb_agg(to_jsonb(t)), '[]'::jsonb) FROM dispatches t WHERE firm_id = $1",
        )
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;

        let bundle = CountsBackupBundle {
            format_version: 1,
            exported_at: Utc::now(),
            firm_id: self.firm_id,
            firm_name,
            firm,
            financial_years,
            users,
            parties,
            accounts,
            commodities,
            crate_types,
            vouchers,
            voucher_entries,
            trades,
            trade_lines,
            trade_charges,
            voucher_bill_allocations,
            crate_movements,
            credit_notes,
            dispatches,
        };
        serde_json::to_vec_pretty(&bundle)
            .map_err(|e| DbError::Config(format!("Failed to serialize backup: {e}")))
    }

    /// Atomically restores all firm data from a backup JSON bundle inside a single transaction.
    pub async fn restore_firm_backup(
        &self,
        bytes: &[u8],
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<String, DbError> {
        let mut bundle: CountsBackupBundle = serde_json::from_slice(bytes)
            .map_err(|e| DbError::Config(format!("Invalid backup file: {e}")))?;
        if bundle.format_version != 1 {
            return Err(DbError::Config(format!(
                "Unsupported backup format version {}.",
                bundle.format_version
            )));
        }

        // Remap firm_id inside all restored rows so restoring onto a fresh DB server works seamlessly.
        let target_firm_str = self.firm_id.to_string();
        for arr in [
            &mut bundle.financial_years,
            &mut bundle.users,
            &mut bundle.parties,
            &mut bundle.accounts,
            &mut bundle.commodities,
            &mut bundle.crate_types,
            &mut bundle.vouchers,
            &mut bundle.trades,
            &mut bundle.voucher_bill_allocations,
            &mut bundle.crate_movements,
            &mut bundle.credit_notes,
            &mut bundle.dispatches,
        ] {
            if let Some(items) = arr.as_array_mut() {
                for item in items {
                    if let Some(obj) = item.as_object_mut()
                        && obj.contains_key("firm_id")
                    {
                        obj.insert("firm_id".into(), Value::String(target_firm_str.clone()));
                    }
                }
            }
        }

        let mut tx = self.pool.begin().await?;

        // Delete existing firm data in child-before-parent FK order
        for sql in [
            "DELETE FROM dispatches WHERE firm_id = $1",
            "DELETE FROM credit_notes WHERE firm_id = $1",
            "DELETE FROM crate_movements WHERE firm_id = $1",
            "DELETE FROM voucher_bill_allocations WHERE firm_id = $1",
            "DELETE FROM trade_charges WHERE trade_id IN (SELECT id FROM trades WHERE firm_id = $1)",
            "DELETE FROM trade_lines WHERE trade_id IN (SELECT id FROM trades WHERE firm_id = $1)",
            "DELETE FROM trades WHERE firm_id = $1",
            "DELETE FROM voucher_entries WHERE voucher_id IN (SELECT id FROM vouchers WHERE firm_id = $1)",
            "DELETE FROM vouchers WHERE firm_id = $1",
            "DELETE FROM crate_types WHERE firm_id = $1",
            "DELETE FROM commodities WHERE firm_id = $1",
            "DELETE FROM accounts WHERE firm_id = $1",
            "DELETE FROM parties WHERE firm_id = $1",
            "DELETE FROM financial_years WHERE firm_id = $1",
            "DELETE FROM users WHERE firm_id = $1",
        ] {
            sqlx::query(sql).bind(self.firm_id).execute(&mut *tx).await?;
        }

        // Restore firm metadata if present
        if let Some(fobj) = bundle.firm.as_object() {
            let name = fobj.get("name").and_then(|v| v.as_str()).unwrap_or(&bundle.firm_name);
            let mandi = fobj.get("mandi_name").and_then(|v| v.as_str()).unwrap_or("Wholesale Fruit Mandi");
            let address = fobj.get("address").and_then(|v| v.as_str());
            let city = fobj.get("city").and_then(|v| v.as_str());
            let phone = fobj.get("phone").and_then(|v| v.as_str());
            let gstin = fobj.get("gstin").and_then(|v| v.as_str());
            let license_no = fobj.get("license_no").and_then(|v| v.as_str());
            sqlx::query(
                r#"UPDATE firms
                   SET name = $2, mandi_name = $3, address = $4, city = $5,
                       phone = $6, gstin = $7, license_no = $8, updated_at = now()
                   WHERE id = $1"#,
            )
            .bind(self.firm_id)
            .bind(name)
            .bind(mandi)
            .bind(address)
            .bind(city)
            .bind(phone)
            .bind(gstin)
            .bind(license_no)
            .execute(&mut *tx)
            .await?;
        }

        // Insert restored rows in parent-before-child FK order
        let restore_steps: [(&str, &Value); 15] = [
            ("INSERT INTO users SELECT * FROM jsonb_populate_recordset(NULL::users, $1)", &bundle.users),
            ("INSERT INTO financial_years SELECT * FROM jsonb_populate_recordset(NULL::financial_years, $1)", &bundle.financial_years),
            ("INSERT INTO parties SELECT * FROM jsonb_populate_recordset(NULL::parties, $1)", &bundle.parties),
            ("INSERT INTO accounts SELECT * FROM jsonb_populate_recordset(NULL::accounts, $1)", &bundle.accounts),
            ("INSERT INTO commodities SELECT * FROM jsonb_populate_recordset(NULL::commodities, $1)", &bundle.commodities),
            ("INSERT INTO crate_types SELECT * FROM jsonb_populate_recordset(NULL::crate_types, $1)", &bundle.crate_types),
            ("INSERT INTO vouchers SELECT * FROM jsonb_populate_recordset(NULL::vouchers, $1)", &bundle.vouchers),
            ("INSERT INTO voucher_entries SELECT * FROM jsonb_populate_recordset(NULL::voucher_entries, $1)", &bundle.voucher_entries),
            ("INSERT INTO trades SELECT * FROM jsonb_populate_recordset(NULL::trades, $1)", &bundle.trades),
            ("INSERT INTO trade_lines SELECT * FROM jsonb_populate_recordset(NULL::trade_lines, $1)", &bundle.trade_lines),
            ("INSERT INTO trade_charges SELECT * FROM jsonb_populate_recordset(NULL::trade_charges, $1)", &bundle.trade_charges),
            ("INSERT INTO voucher_bill_allocations SELECT * FROM jsonb_populate_recordset(NULL::voucher_bill_allocations, $1)", &bundle.voucher_bill_allocations),
            ("INSERT INTO crate_movements SELECT * FROM jsonb_populate_recordset(NULL::crate_movements, $1)", &bundle.crate_movements),
            ("INSERT INTO credit_notes SELECT * FROM jsonb_populate_recordset(NULL::credit_notes, $1)", &bundle.credit_notes),
            ("INSERT INTO dispatches SELECT * FROM jsonb_populate_recordset(NULL::dispatches, $1)", &bundle.dispatches),
        ];

        for (sql, val) in restore_steps {
            sqlx::query(sql).bind(val).execute(&mut *tx).await?;
        }

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'backup', NULL, 'restore', $2, $3, $4)"#,
        )
        .bind(self.firm_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({
            "restored_firm": bundle.firm_name,
            "exported_at": bundle.exported_at.to_rfc3339(),
        }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(format!(
            "Restored backup for '{}' (exported {})",
            bundle.firm_name,
            bundle.exported_at.format("%d-%m-%Y %H:%M UTC")
        ))
    }
}
