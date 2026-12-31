use crate::DbError;
use argon2::Argon2;
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};

/// Hashes a password with Argon2id and a unique random salt (PHC string format).
pub fn hash_password(password: &str) -> Result<String, DbError> {
    if password.len() < 4 {
        return Err(DbError::Config(
            "Password must be at least 4 characters.".into(),
        ));
    }
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| DbError::Config(format!("Password hashing failed: {e}")))?;
    Ok(hash.to_string())
}

/// Verifies a plaintext password against a stored Argon2id PHC hash string.
pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(stored_hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_and_verifies_argon2id() {
        let h = hash_password("jjfruits-2026").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("jjfruits-2026", &h));
        assert!(!verify_password("wrong-pass", &h));
    }
}
