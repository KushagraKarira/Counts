use crate::DbError;
use argon2::Argon2;
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};

/// Hashes a password with Argon2id and a unique random salt (PHC string format).
/// Returns an empty string when `password` is empty (passwordless account).
pub fn hash_password(password: &str) -> Result<String, DbError> {
    if password.is_empty() {
        return Ok(String::new());
    }
    if password.len() < 4 {
        return Err(DbError::Config(
            "Password must be empty or at least 4 characters.".into(),
        ));
    }
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map_err(|e| DbError::Config(format!("Password hashing failed: {e}")))?;
    Ok(hash.to_string())
}

/// Verifies a plaintext password against a stored Argon2id PHC hash string.
/// Empty stored hash indicates a passwordless account (matches an empty password).
pub fn verify_password(password: &str, stored_hash: &str) -> bool {
    if stored_hash.is_empty() {
        return password.is_empty();
    }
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
        let h = hash_password("counts-mandi-2026").unwrap();
        assert!(h.starts_with("$argon2id$"));
        assert!(verify_password("counts-mandi-2026", &h));
        assert!(!verify_password("wrong-pass", &h));
    }

    #[test]
    fn allows_optional_empty_password() {
        let h = hash_password("").unwrap();
        assert!(h.is_empty());
        assert!(verify_password("", &h));
        assert!(!verify_password("anything", &h));
        assert!(hash_password("ab").is_err());
    }
}
