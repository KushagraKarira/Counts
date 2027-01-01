use super::*;

impl PostgresStore {
    pub async fn has_any_users(&self) -> Result<bool, DbError> {
        let count: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM users WHERE firm_id = $1 AND lower(username) <> 'root'",
        )
        .bind(self.firm_id)
        .fetch_one(&self.pool)
        .await?;
        Ok(count > 0)
    }

    pub async fn bootstrap_root(
        &self,
        username: &str,
        display_name: &str,
        password: &str,
    ) -> Result<UserAccount, DbError> {
        if self.has_any_users().await? {
            return Err(DbError::Auth(
                "Users already exist; sign in with an existing account.".into(),
            ));
        }
        let uname = username.trim().to_lowercase();
        if uname.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "username",
            )));
        }
        if uname == "root" {
            return Err(DbError::Auth("Username 'root' is reserved.".into()));
        }
        let dname = if display_name.trim().is_empty() {
            "Administrator".to_string()
        } else {
            display_name.trim().to_string()
        };
        let hash = hash_password(password)?;
        let id = Uuid::new_v4();
        let now = Utc::now();

        sqlx::query(
            r#"INSERT INTO users (id, firm_id, username, display_name, role, password_hash, is_active, created_at)
               VALUES ($1, $2, $3, $4, 'admin', $5, TRUE, $6)"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(&uname)
        .bind(&dname)
        .bind(&hash)
        .bind(now)
        .execute(&self.pool)
        .await?;

        Ok(UserAccount {
            id,
            firm_id: self.firm_id,
            username: uname,
            display_name: dname,
            role: UserRole::Admin,
            is_active: true,
            last_login_at: Some(now),
            created_at: now,
        })
    }

    pub async fn authenticate(
        &self,
        username: &str,
        password: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        let uname = username.trim().to_lowercase();
        let row = sqlx::query(
            r#"SELECT id, firm_id, username, display_name, role, password_hash, is_active,
                      last_login_at, created_at
               FROM users
               WHERE firm_id = $1 AND lower(username) = $2"#,
        )
        .bind(self.firm_id)
        .bind(&uname)
        .fetch_optional(&self.pool)
        .await?
        .ok_or_else(|| DbError::Auth("Invalid username or password.".into()))?;

        let active: bool = row.get("is_active");
        if !active {
            return Err(DbError::Auth("This user account is deactivated.".into()));
        }
        let stored_hash: String = row.get("password_hash");
        if !verify_password(password, &stored_hash) {
            return Err(DbError::Auth("Invalid username or password.".into()));
        }

        let id: Uuid = row.get("id");
        let now = Utc::now();
        sqlx::query("UPDATE users SET last_login_at = $2 WHERE id = $1")
            .bind(id)
            .bind(now)
            .execute(&self.pool)
            .await?;

        let _ = sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'login', $3, $4, '{}'::jsonb)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(&uname)
        .bind(workstation)
        .execute(&self.pool)
        .await;

        Ok(UserAccount {
            id,
            firm_id: row.get("firm_id"),
            username: row.get("username"),
            display_name: row.get("display_name"),
            role: UserRole::from_db(row.get::<String, _>("role").as_str()),
            is_active: active,
            last_login_at: Some(now),
            created_at: row.get("created_at"),
        })
    }

    pub async fn list_users(&self) -> Result<Vec<UserAccount>, DbError> {
        let rows = sqlx::query(
            r#"SELECT id, firm_id, username, display_name, role, is_active, last_login_at, created_at
               FROM users
               WHERE firm_id = $1
               ORDER BY CASE role
                   WHEN 'root' THEN 0
                   WHEN 'admin' THEN 1
                   WHEN 'accountant' THEN 2
                   ELSE 3
               END, lower(username)"#,
        )
        .bind(self.firm_id)
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(|r| UserAccount {
                id: r.get("id"),
                firm_id: r.get("firm_id"),
                username: r.get("username"),
                display_name: r.get("display_name"),
                role: UserRole::from_db(r.get::<String, _>("role").as_str()),
                is_active: r.get("is_active"),
                last_login_at: r.get("last_login_at"),
                created_at: r.get("created_at"),
            })
            .collect())
    }

    pub async fn create_user(
        &self,
        req: CreateUserRequest,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<UserAccount, DbError> {
        let uname = req.username.trim().to_lowercase();
        let dname = req.display_name.trim();
        if uname.is_empty() || dname.is_empty() {
            return Err(DbError::Core(counts_core::CoreError::MissingField(
                "username and display name",
            )));
        }
        if uname == "root" {
            return Err(DbError::Auth("Username 'root' is reserved.".into()));
        }
        let hash = hash_password(&req.password)?;
        let id = Uuid::new_v4();
        let now = Utc::now();

        let mut tx = self.pool.begin().await?;
        sqlx::query(
            r#"INSERT INTO users (id, firm_id, username, display_name, role, password_hash, is_active, created_at)
               VALUES ($1, $2, $3, $4, $5, $6, TRUE, $7)"#,
        )
        .bind(id)
        .bind(self.firm_id)
        .bind(&uname)
        .bind(dname)
        .bind(req.role.as_str())
        .bind(&hash)
        .bind(now)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'create', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "username": uname, "role": req.role.as_str() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(UserAccount {
            id,
            firm_id: self.firm_id,
            username: uname,
            display_name: dname.to_string(),
            role: req.role,
            is_active: true,
            last_login_at: None,
            created_at: now,
        })
    }

    pub async fn update_user(
        &self,
        user_id: Uuid,
        display_name: &str,
        role: UserRole,
        is_active: bool,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("SELECT username, role FROM users WHERE id = $1 AND firm_id = $2")
            .bind(user_id)
            .bind(self.firm_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| DbError::NotFound("User not found".into()))?;
        let target_username: String = row.get("username");
        let cur_role = UserRole::from_db(row.get::<String, _>("role").as_str());
        if cur_role == UserRole::Root || target_username.eq_ignore_ascii_case("root") {
            return Err(DbError::Auth(
                "Cannot modify protected system account.".into(),
            ));
        }

        sqlx::query(
            r#"UPDATE users SET display_name = $3, role = $4, is_active = $5
               WHERE id = $1 AND firm_id = $2"#,
        )
        .bind(user_id)
        .bind(self.firm_id)
        .bind(display_name.trim())
        .bind(role.as_str())
        .bind(is_active)
        .execute(&mut *tx)
        .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'update', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(user_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "role": role.as_str(), "is_active": is_active }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }

    pub async fn reset_user_password(
        &self,
        user_id: Uuid,
        new_password: &str,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query("SELECT username, role FROM users WHERE id = $1 AND firm_id = $2")
            .bind(user_id)
            .bind(self.firm_id)
            .fetch_optional(&mut *tx)
            .await?
            .ok_or_else(|| DbError::NotFound("User not found".into()))?;
        let target_username: String = row.get("username");
        let target_role = UserRole::from_db(row.get::<String, _>("role").as_str());
        if target_role == UserRole::Root || target_username.eq_ignore_ascii_case("root") {
            return Err(DbError::Auth(
                "Cannot modify protected system account.".into(),
            ));
        }

        let hash = hash_password(new_password)?;
        sqlx::query("UPDATE users SET password_hash = $3 WHERE id = $1 AND firm_id = $2")
            .bind(user_id)
            .bind(self.firm_id)
            .bind(&hash)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'password_reset', $3, $4, '{}'::jsonb)"#,
        )
        .bind(self.firm_id)
        .bind(user_id)
        .bind(actor)
        .bind(workstation)
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(())
    }

    pub async fn delete_user(
        &self,
        user_id: Uuid,
        actor_id: Uuid,
        actor: &str,
        workstation: Option<&str>,
    ) -> Result<(), DbError> {
        if user_id == actor_id {
            return Err(DbError::Auth(
                "Cannot delete your own currently signed-in account.".into(),
            ));
        }
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query(
            "SELECT username, role FROM users WHERE id = $1 AND firm_id = $2",
        )
        .bind(user_id)
        .bind(self.firm_id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(|| DbError::NotFound("User not found".into()))?;

        let target_username: String = row.get("username");
        let target_role = UserRole::from_db(row.get::<String, _>("role").as_str());
        if target_role == UserRole::Root || target_username.eq_ignore_ascii_case("root") {
            return Err(DbError::Auth(
                "Cannot delete protected system account.".into(),
            ));
        }

        sqlx::query("DELETE FROM users WHERE id = $1 AND firm_id = $2")
            .bind(user_id)
            .bind(self.firm_id)
            .execute(&mut *tx)
            .await?;

        sqlx::query(
            r#"INSERT INTO audit_log (firm_id, entity_type, entity_id, action, actor, workstation, details)
               VALUES ($1, 'user', $2, 'delete', $3, $4, $5)"#,
        )
        .bind(self.firm_id)
        .bind(user_id)
        .bind(actor)
        .bind(workstation)
        .bind(serde_json::json!({ "username": target_username, "role": target_role.as_str() }))
        .execute(&mut *tx)
        .await?;

        tx.commit().await?;
        Ok(())
    }
}
