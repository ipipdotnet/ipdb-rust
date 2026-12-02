use ipdb::{City, Error};
use serde::Deserialize;

#[derive(Deserialize)]
struct Reference {
    build: i64,
    ipv4: bool,
    ipv6: bool,
    fields: Vec<String>,
    queries: Vec<Query>,
}

#[derive(Deserialize)]
struct Query {
    ip: String,
    #[serde(default)]
    values: Vec<String>,
    #[serde(default)]
    error: String,
}

#[test]
fn matches_unmodified_go_reader_on_real_database() {
    // The database is not committed; see tests/fixtures/README.md.
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/city.free.ipdb");
    let Ok(bytes) = std::fs::read(path) else {
        eprintln!("skipping: {path} not found");
        return;
    };
    let db = City::from_vec(bytes).unwrap();
    let reference: Reference =
        serde_json::from_str(include_str!("fixtures/go_expected.json")).unwrap();
    assert_eq!(db.build_time(), reference.build);
    assert_eq!(db.is_ipv4(), reference.ipv4);
    assert_eq!(db.is_ipv6(), reference.ipv6);
    assert_eq!(db.fields(), reference.fields);
    assert_eq!(reference.queries.len(), 2060);
    for query in reference.queries {
        match db.find(&query.ip, "CN") {
            Ok(values) => {
                assert!(query.error.is_empty(), "{}", query.ip);
                assert_eq!(values, query.values, "{}", query.ip);
                let map = db.find_map(&query.ip, "CN").unwrap();
                for (field, value) in reference.fields.iter().zip(&query.values) {
                    assert_eq!(map[field.as_str()], value, "{}", query.ip);
                }
                let info = db.find_info(&query.ip, "CN").unwrap();
                assert_eq!(info.country_name, map["country_name"], "{}", query.ip);
                assert_eq!(info.region_name, map["region_name"], "{}", query.ip);
                assert_eq!(info.city_name, map["city_name"], "{}", query.ip);
            }
            Err(error) => {
                let go_error = match error {
                    Error::IpFormat => "Query IP Format error.",
                    Error::UnsupportedIpv4 => "IPv4 not support",
                    Error::UnsupportedIpv6 => "IPv6 not support",
                    Error::DataNotExists => "data is not exists",
                    _ => panic!("unexpected error for {}: {error}", query.ip),
                };
                assert_eq!(go_error, query.error, "{}", query.ip);
            }
        }
    }
}
