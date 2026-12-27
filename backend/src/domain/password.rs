use std::collections::HashSet;
use std::sync::OnceLock;

use argon2::{
    Argon2,
    password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString, rand_core::OsRng},
};

const COMMON_PASSWORDS_1000: &str = include_str!("common_passwords.txt");
const COMMON_PASSWORDS_10000: &str = include_str!("common_passwords_10000.txt");

fn parse_set(content: &'static str) -> HashSet<&'static str> {
    content
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .collect()
}

fn common_passwords_1000() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| parse_set(COMMON_PASSWORDS_1000))
}

fn common_passwords_10000() -> &'static HashSet<&'static str> {
    static SET: OnceLock<HashSet<&'static str>> = OnceLock::new();
    SET.get_or_init(|| parse_set(COMMON_PASSWORDS_10000))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PasswordList {
    Top1000,
    Top10000,
}

impl PasswordList {
    pub fn from_setting(value: &str) -> Self {
        if value == "top10000" {
            Self::Top10000
        } else {
            Self::Top1000
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct PasswordPolicy {
    pub min_length: usize,
    pub list: PasswordList,
    pub history_count: usize,
}

impl Default for PasswordPolicy {
    fn default() -> Self {
        Self {
            min_length: 4,
            list: PasswordList::Top1000,
            history_count: 5,
        }
    }
}

/// Validate password with a configurable policy.
pub fn validate_password_with_policy(
    password: &str,
    policy: &PasswordPolicy,
) -> Result<(), String> {
    let length = password.chars().count();
    if length < policy.min_length {
        return Err(format!(
            "Password must be at least {} characters long",
            policy.min_length
        ));
    }
    if length > 256 {
        return Err("Password is too long (max 256 characters)".to_string());
    }
    let lower = password.to_lowercase();
    let blocked = match policy.list {
        PasswordList::Top1000 => common_passwords_1000().contains(lower.as_str()),
        PasswordList::Top10000 => common_passwords_10000().contains(lower.as_str()),
    };
    if blocked {
        return Err("Password is too common".to_string());
    }
    Ok(())
}

/// Default policy validation (min 4, top-1000) used by unit tests and initial setup.
pub fn validate_password(password: &str) -> Result<(), &'static str> {
    let length = password.chars().count();
    if length < 4 {
        return Err("Password must be at least 4 characters long");
    }
    if length > 256 {
        return Err("Password is too long (max 256 characters)");
    }
    if common_passwords_1000().contains(password.to_lowercase().as_str()) {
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
    fn policy_supports_top10k_and_custom_length() {
        let policy = PasswordPolicy {
            min_length: 8,
            list: PasswordList::Top10000,
            history_count: 5,
        };
        assert!(validate_password_with_policy("short", &policy).is_err());
        assert!(validate_password_with_policy("tapiora-2026!", &policy).is_ok());
        assert!(validate_password_with_policy("password", &policy).is_err());
    }

    #[test]
    fn hash_and_verify_roundtrip() {
        let hash = hash_password("Tapiora-2026!").expect("hash");
        assert!(verify_password("Tapiora-2026!", &hash));
        assert!(!verify_password("wrong", &hash));
    }
}
