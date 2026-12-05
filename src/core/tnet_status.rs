/// Human-readable names of TMUTP/TBIP status codes.
pub fn status_name(code: u16) -> &'static str {
    match code {
        20 => "OK",
        21 => "MOVED",
        22 => "OK EMPTY",
        23 => "MULTIPLE CHOICES",
        30 => "BAD REQUEST",
        31 => "NOT FOUND",
        32 => "FORBIDDEN",
        40 => "SERVER ERROR",
        41 => "NOT IMPLEMENTED",
        42 => "SERVICE UNAVAILABLE",
        50 => "METHOD NOT ALLOWED",
        51 => "VERSION NOT SUPPORTED",
        52 => "INVALID RANGE",
        53 => "RANGE NOT SATISFIABLE",
        54 => "UNSUPPORTED RANGE",
        55 => "REQUIRE SECURE",
        _ => "UNKNOWN",
    }
}

/// All status codes that can produce a `TERR-<code>` page.
#[allow(dead_code)]
pub const STATUS_CODES: &[u16] = &[
    20, 21, 22, 23, 30, 31, 32, 40, 41, 42, 50, 51, 52, 53, 54, 55,
];
