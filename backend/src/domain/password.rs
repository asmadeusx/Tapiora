use std::collections::HashSet;
use std::sync::OnceLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};

const COMMON_PASSWORDS: &str = include_str!("common_passwords.txt");

fn common_passwords() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| {
        COMMON_PASSWORDS
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .collect()
    })
}

/// Validate password policy: min 4 chars, not in top-1000 common passwords, no max length.
pub fn validate_password(password: &str) -> Result<(), &'static str> {
    if password.chars().count() < 4 {
        return Err("Password must be at least 4 characters long");
    }
    if common_passwords().contains(password.to_lowercase().as_str()) {
        return Err("Password is too common");
    }
    Ok(())
}

pub fn hash_password(password: &str) -> Result<String, String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|hash| hash.to_string())
        .map_err(|err| err.to_string())
}

pub fn verify_password(password: &str, password_hash: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(password_hash) else {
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
    fn rejects_short_and_common_passwords() {
        assert!(validate_password("abc").is_err());
        assert!(validate_password("password").is_err());
        assert!(validate_password("qwerty").is_err());
    }

    #[test]
    fn accepts_reasonable_password() {
        assert!(validate_password("Tapiora-2026!").is_ok());
    }

    #[test]
    fn hash_and_verify_roundtrip() {
        let hash = hash_password("Tapiora-2026!").expect("hash");
        assert!(verify_password("Tapiora-2026!", &hash));
        assert!(!verify_password("wrong", &hash));
    }
}
