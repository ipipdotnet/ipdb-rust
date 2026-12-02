use ipdb::{City, Error, IPV4, IPV6, Reader, Risk};
use serde_json::{Value, json};
use std::net::IpAddr;

fn pack(meta: &Value, data: &[u8]) -> Vec<u8> {
    let header = serde_json::to_vec(meta).unwrap();
    let mut bytes = (header.len() as u32).to_be_bytes().to_vec();
    bytes.extend(header);
    bytes.extend(data);
    bytes
}

fn unpack(bytes: &[u8]) -> (Value, Vec<u8>) {
    let len = u32::from_be_bytes(bytes[..4].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&bytes[4..4 + len]).unwrap(),
        bytes[4 + len..].to_vec(),
    )
}

// Explicit ::ffff/96 path with separate low/high IPv4 records and a IPv6 record.
fn fixture(fields: &[&str], languages: Value, records: [&[u8]; 3], version: u16) -> Vec<u8> {
    let nodes = 97u32;
    let mut data = vec![0; nodes as usize * 8 + 1];
    let mut pointers = Vec::new();
    for record in records {
        pointers.push(nodes + (data.len() - nodes as usize * 8) as u32);
        data.extend((record.len() as u16).to_be_bytes());
        data.extend(record);
    }
    for node in 0..96usize {
        let branch = usize::from(node >= 80);
        data[node * 8 + branch * 4..node * 8 + branch * 4 + 4]
            .copy_from_slice(&((node + 1) as u32).to_be_bytes());
        data[node * 8 + (1 - branch) * 4..node * 8 + (1 - branch) * 4 + 4]
            .copy_from_slice(&pointers[2].to_be_bytes());
    }
    data[96 * 8..96 * 8 + 4].copy_from_slice(&pointers[0].to_be_bytes());
    data[96 * 8 + 4..97 * 8].copy_from_slice(&pointers[1].to_be_bytes());
    pack(
        &json!({
            "build": 1540000000i64, "ip_version": version,
            "languages": languages, "node_count": nodes, "total_size": data.len(),
            "fields": fields,
        }),
        &data,
    )
}

fn simple(version: u16) -> Vec<u8> {
    fixture(
        &["country_name", "city_name", "unknown"],
        json!({"CN": 0, "EN": 3}),
        [
            "中国\t低位\t\tChina\tLow\t".as_bytes(),
            "美国\t高位\tx\tUSA\tHigh\ty".as_bytes(),
            "IPv6\t城市\tz\tIPv6\tCity\tz".as_bytes(),
        ],
        version,
    )
}

#[test]
fn languages_ipv4_ipv6_and_metadata() {
    let db = Reader::from_bytes(simple(IPV4 | IPV6)).unwrap();
    assert!(db.is_ipv4() && db.is_ipv6());
    assert_eq!(db.build_time(), 1540000000);
    assert_eq!(db.languages(), ["CN", "EN"]);
    assert_eq!(db.fields(), ["country_name", "city_name", "unknown"]);
    for ip in ["0.0.0.0", "1.1.1.1", "127.255.255.255"] {
        assert_eq!(db.find(ip, "CN").unwrap(), ["中国", "低位", ""]);
        assert_eq!(db.find(ip, "EN").unwrap(), ["China", "Low", ""]);
    }
    for ip in ["128.0.0.0", "255.255.255.255"] {
        assert_eq!(db.find(ip, "EN").unwrap(), ["USA", "High", "y"]);
    }
    assert_eq!(db.find("2001:db8::1", "CN").unwrap(), ["IPv6", "城市", "z"]);
    assert_eq!(db.find("::", "EN").unwrap(), ["IPv6", "City", "z"]);
    assert_eq!(
        db.find("::ffff:1.1.1.1", "CN").unwrap(),
        db.find("1.1.1.1", "CN").unwrap()
    );
    assert_eq!(
        db.find_ip("::ffff:8000:0".parse::<IpAddr>().unwrap(), "CN")
            .unwrap(),
        db.find("128.0.0.0", "CN").unwrap()
    );
    // IPv4-compatible IPv6 is not IPv4-mapped, just as in Go.
    assert_eq!(db.find("::1.1.1.1", "CN").unwrap()[0], "IPv6");
    let map = db.find_map("1.1.1.1", "CN").unwrap();
    assert_eq!(map["country_name"], "中国");
    assert_eq!(map["unknown"], "");
}

#[test]
fn invalid_addresses_and_unsupported_queries() {
    let v4 = Reader::from_vec(simple(IPV4)).unwrap();
    for addr in [
        "",
        "1.2.3",
        "256.0.0.1",
        "01.1.1.1",
        "host",
        "::1%lo",
        "1.1.1.1:80",
    ] {
        assert!(
            matches!(v4.find(addr, "CN"), Err(Error::IpFormat)),
            "{addr}"
        );
    }
    assert!(matches!(v4.find("::1", "CN"), Err(Error::UnsupportedIpv6)));
    assert!(matches!(
        v4.find("1.1.1.1", "cn"),
        Err(Error::UnsupportedLanguage)
    ));
    assert!(matches!(
        v4.find("invalid", "XX"),
        Err(Error::UnsupportedLanguage)
    ));
    let v6 = Reader::from_vec(simple(IPV6)).unwrap();
    for addr in ["1.1.1.1", "::ffff:1.1.1.1"] {
        assert!(matches!(v6.find(addr, "CN"), Err(Error::UnsupportedIpv4)));
    }
}

#[test]
fn typed_city_and_nested_json() {
    let record = concat!(
        "中国\t河北\t石家庄\tcustom\t",
        r#"{"district_name":"桥西区","latitude":"38"}"#,
        "\t",
        r#"[{"asn":4134,"reg":"apnic","cc":"CN","net":"1.0.0.0/24","org":"test","type":"isp","domain":"example.net"}]"#,
        "\tCN"
    );
    let bytes = fixture(
        &[
            "country_name",
            "region_name",
            "city_name",
            "future_field",
            "district_info",
            "asn_info",
            "country_code",
        ],
        json!({"CN": 0}),
        [record.as_bytes(); 3],
        IPV4 | IPV6,
    );
    let db = City::from_bytes(&bytes).unwrap();
    let info = db.find_info("1.1.1.1", "CN").unwrap();
    assert_eq!(info.country_name, "中国");
    assert_eq!(info.region_name, "河北");
    assert_eq!(info.city_name, "石家庄");
    assert_eq!(info.owner_domain, "");
    assert_eq!(info.district_info.district_name, "桥西区");
    assert_eq!(info.district_info.latitude, "38");
    assert_eq!(info.asn_info[0].asn, 4134);
    assert_eq!(info.asn_info[0].registry, "apnic");
    assert_eq!(info.asn_info[0].country, "CN");
    assert_eq!(info.asn_info[0].r#type, "isp");
    assert_eq!(
        db.find_map("1.1.1.1", "CN").unwrap()["future_field"],
        "custom"
    );
    let json = serde_json::to_value(&info).unwrap();
    assert_eq!(json["asn_info"][0]["reg"], "apnic");
}

#[test]
fn malformed_nested_json_uses_defaults() {
    for record in [
        "bad\tbad\tChina",
        "null\tnull\tChina",
        "{\"latitude\":42}\t[42]\tChina",
        "{}\t[]\tChina",
    ] {
        let bytes = fixture(
            &["district_info", "asn_info", "country_name"],
            json!({"CN": 0}),
            [record.as_bytes(); 3],
            IPV4,
        );
        let info = City::from_bytes(bytes)
            .unwrap()
            .find_info("1.1.1.1", "CN")
            .unwrap();
        assert!(info.asn_info.is_empty());
        assert_eq!(info.district_info, Default::default());
        assert_eq!(info.country_name, "China");
    }
}

#[test]
fn risk_database() {
    let bytes = fixture(
        &["country_name", "score", "behavior"],
        json!({"CN": 0}),
        [b"CN\t80\tproxy"; 3],
        IPV4,
    );
    let info = Risk::from_bytes(&bytes)
        .unwrap()
        .find_info("1.1.1.1")
        .unwrap();
    assert_eq!(info.score, 80);
    assert_eq!(info.behavior, "proxy");
    assert_eq!(info.country_code, "");
    for score in ["invalid", "9223372036854775808", ""] {
        let bytes = fixture(&["score"], json!({"CN": 0}), [score.as_bytes(); 3], IPV4);
        assert_eq!(
            Risk::from_bytes(bytes)
                .unwrap()
                .find_info("1.1.1.1")
                .unwrap()
                .score,
            0
        );
    }
}

#[test]
fn reload_is_transactional_and_clones_are_independent() {
    let mut db = City::from_bytes(simple(IPV4)).unwrap();
    let clone = db.clone();
    assert!(db.reload_from_bytes([0, 1, 2]).is_err());
    assert_eq!(db.find("1.1.1.1", "CN").unwrap()[0], "中国");
    let new = fixture(&["country_name"], json!({"CN": 0}), [b"New"; 3], IPV4);
    db.reload_from_bytes(new).unwrap();
    assert_eq!(db.find_info("1.1.1.1", "CN").unwrap().country_name, "New");
    assert_eq!(clone.find("1.1.1.1", "CN").unwrap()[0], "中国");
    let result = std::thread::spawn(move || clone.find_info("1.1.1.1", "CN").unwrap());
    assert_eq!(result.join().unwrap().country_name, "中国");
}

#[test]
fn file_loading_and_reload() {
    let path = std::env::temp_dir().join(format!("ipdb-rust-{}-reload.ipdb", std::process::id()));
    std::fs::write(&path, simple(IPV4)).unwrap();
    let mut db = City::new(&path).unwrap();
    std::fs::write(&path, b"bad").unwrap();
    assert!(db.reload(&path).is_err());
    assert_eq!(db.find("1.1.1.1", "CN").unwrap()[0], "中国");
    std::fs::write(&path, simple(IPV6)).unwrap();
    db.reload(&path).unwrap();
    assert!(!db.is_ipv4() && db.is_ipv6());
    std::fs::remove_file(&path).unwrap();
    assert!(matches!(db.reload(&path), Err(Error::Io(_))));
    assert!(db.is_ipv6());
}

#[test]
fn truncated_files_and_invalid_headers() {
    let valid = simple(IPV4 | IPV6);
    for len in 0..valid.len() {
        assert!(Reader::from_bytes(&valid[..len]).is_err(), "length {len}");
    }
    let mut extra = valid.clone();
    extra.push(0);
    assert!(matches!(Reader::from_bytes(extra), Err(Error::FileSize)));
    assert!(matches!(Reader::from_bytes([255; 4]), Err(Error::FileSize)));
    assert!(matches!(
        Reader::from_bytes([0, 0, 0, 1, b'x']),
        Err(Error::Json(_))
    ));
    for (key, value) in [
        ("languages", json!({})),
        ("fields", json!([])),
        ("node_count", json!(0)),
        ("node_count", json!(u32::MAX)),
        ("ip_version", json!(0)),
    ] {
        let (mut meta, data) = unpack(&valid);
        meta[key] = value;
        assert!(
            matches!(Reader::from_vec(pack(&meta, &data)), Err(Error::MetaData)),
            "{key}"
        );
    }
    for value in [json!(-1), json!("bad"), Value::Null] {
        let (mut meta, data) = unpack(&valid);
        meta["languages"]["CN"] = value;
        assert!(Reader::from_vec(pack(&meta, &data)).is_err());
    }
}

#[test]
fn corrupt_records_and_missing_data_return_errors() {
    let valid = simple(IPV4 | IPV6);
    let (meta, mut data) = unpack(&valid);
    // Out-of-bounds leaf pointer.
    data[96 * 8..96 * 8 + 4].copy_from_slice(&u32::MAX.to_be_bytes());
    let db = Reader::from_vec(pack(&meta, &data)).unwrap();
    assert!(matches!(db.find("1.1.1.1", "CN"), Err(Error::Database)));
    let (_, mut data) = unpack(&valid);
    // A leaf pointing to the final byte cannot contain a 2-byte length.
    let pointer = 97 + (data.len() - 97 * 8 - 1) as u32;
    data[96 * 8..96 * 8 + 4].copy_from_slice(&pointer.to_be_bytes());
    let db = Reader::from_vec(pack(&meta, &data)).unwrap();
    assert!(matches!(db.find("1.1.1.1", "CN"), Err(Error::Database)));
    let (_, mut data) = unpack(&valid);
    data[97 * 8 + 1..97 * 8 + 3].copy_from_slice(&u16::MAX.to_be_bytes());
    let db = Reader::from_vec(pack(&meta, &data)).unwrap();
    assert!(matches!(db.find("1.1.1.1", "CN"), Err(Error::Database)));
    let (_, mut data) = unpack(&valid);
    data[96 * 8..96 * 8 + 4].copy_from_slice(&97u32.to_be_bytes());
    let db = Reader::from_vec(pack(&meta, &data)).unwrap();
    assert!(matches!(
        db.find("1.1.1.1", "CN"),
        Err(Error::DataNotExists)
    ));
    // Cyclic trie does not hang after all address bits have been consumed.
    let (_, mut data) = unpack(&valid);
    data[..8].fill(0);
    let db = Reader::from_vec(pack(&meta, &data)).unwrap();
    assert!(matches!(db.find("::", "CN"), Err(Error::DataNotExists)));
    for record in [b"\xff".as_slice(), b"short"] {
        let bytes = fixture(&["a", "b"], json!({"CN": 0}), [record; 3], IPV4);
        assert!(matches!(
            Reader::from_bytes(bytes).unwrap().find("1.1.1.1", "CN"),
            Err(Error::Database)
        ));
    }
    let bytes = fixture(&["a"], json!({"CN": 10}), [b"x"; 3], IPV4);
    assert!(matches!(
        Reader::from_bytes(bytes).unwrap().find("1.1.1.1", "CN"),
        Err(Error::Database)
    ));
}

#[test]
fn deterministic_corruption_smoke_test() {
    let valid = simple(IPV4 | IPV6);
    let mut seed = 42u32;
    for _ in 0..2048 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let mut bytes = valid.clone();
        let index = seed as usize % bytes.len();
        bytes[index] ^= (seed >> 24) as u8;
        if let Ok(db) = Reader::from_vec(bytes) {
            for ip in ["1.1.1.1", "255.255.255.255", "::", "2001:db8::1"] {
                let _ = db.find(ip, "CN");
            }
        }
    }
}
