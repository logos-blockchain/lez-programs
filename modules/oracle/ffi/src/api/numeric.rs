//! Exact unsigned decimals: digits only, no sign, fraction, exponent or whitespace. JSON numbers
//! never reach these parsers.

use super::OracleApiError;

fn parse<T: std::str::FromStr>(value: &str) -> Result<T, OracleApiError> {
    if value.is_empty() || !value.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(OracleApiError::new("invalid_numeric_value"));
    }
    value
        .parse()
        .map_err(|_| OracleApiError::new("invalid_numeric_value"))
}

pub fn parse_u64(value: &str) -> Result<u64, OracleApiError> {
    parse(value)
}

pub fn parse_u128(value: &str) -> Result<u128, OracleApiError> {
    parse(value)
}
