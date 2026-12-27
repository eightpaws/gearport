//! Secret-name blacklist for detection and report paths. The Rust twin of
//! `tools/probe_common.py`: names matching the blacklist are never echoed in
//! reports or logs — only counted. Normalization strips every non-alphanumeric
//! character and lowercases, so `Serial-Number`, `serial_number`, and
//! `SERIALNUMBER` all match.

/// Substring matches after normalization.
const SECRET_SUBSTRINGS: [&str; 15] = [
    "token",
    "secret",
    "passw",
    "credential",
    "auth",
    "apikey",
    "api_key",
    "serial",
    "hostid",
    "email",
    "account",
    "signature",
    "privkey",
    "privatekey",
    "private_key",
];

/// Exact matches after normalization.
const SECRET_EXACT: [&str; 4] = ["pin", "otp", "oauth", "bearer"];

/// True if `name` matches the secret blacklist.
pub fn name_is_secret(name: &str) -> bool {
    let normalized: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .flat_map(char::to_lowercase)
        .collect();
    SECRET_EXACT.contains(&normalized.as_str())
        || SECRET_SUBSTRINGS
            .iter()
            .any(|substr| normalized.contains(substr))
}

#[cfg(test)]
mod tests {
    use super::name_is_secret;

    #[test]
    fn substrings_match() {
        for name in [
            "serialNumber",
            "serial_number",
            "SERIALNUMBER",
            "hostId",
            "analytics_hostid",
            "api_key",
            "apiKey",
            "my-secret-thing",
            "password",
            "credential_store",
            "authorization",
            "private_key",
            "email_address",
        ] {
            assert!(name_is_secret(name), "expected {name} to be secret");
        }
    }

    #[test]
    fn exact_matches() {
        for name in ["pin", "PIN", "otp", "OAuth", "bearer"] {
            assert!(name_is_secret(name), "expected {name} to be secret");
        }
    }

    #[test]
    fn whitelist_names_are_not_secret() {
        for name in [
            "name",
            "modelId",
            "baseModelId",
            "label",
            "uuid",
            "Analytics",
            "AnalyticsFirstTime",
            "maxUpscaleResolution",
            "current_profile_id",
            "applicationId",
        ] {
            assert!(!name_is_secret(name), "expected {name} not to be secret");
        }
    }
}
