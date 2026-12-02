use crate::{Reader, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, ops::Deref, path::Path};

macro_rules! info {
    ($name:ident { $($field:ident),* $(,)? } $(; $($nested:ident: $ty:ty),* $(,)?)?) => {
        #[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
        #[serde(default)]
        pub struct $name {
            $(pub $field: String,)*
            $($(pub $nested: $ty,)*)?
        }

        impl $name {
            fn from_map(map: &BTreeMap<&str, &str>) -> Self {
                Self {
                    $($field: map.get(stringify!($field)).copied().unwrap_or("").to_owned(),)*
                    // Go leaves nested fields at their defaults on malformed JSON.
                    $($($nested: map.get(stringify!($nested))
                        .and_then(|value| serde_json::from_str(value).ok())
                        .unwrap_or_default(),)*)?
                }
            }
        }
    };
}

/// District object embedded as JSON in a City record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct DistrictInfo {
    pub country_name: String,
    pub region_name: String,
    pub city_name: String,
    pub district_name: String,
    pub china_admin_code: String,
    pub covering_radius: String,
    pub latitude: String,
    pub longitude: String,
}

/// ASN object embedded as JSON in a City record.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct AsnInfo {
    pub asn: i64,
    #[serde(rename = "reg")]
    pub registry: String,
    #[serde(rename = "cc")]
    pub country: String,
    pub net: String,
    pub org: String,
    #[serde(rename = "type")]
    pub r#type: String,
    pub domain: String,
}

info!(CityInfo {
    country_name, region_name, city_name, district_name, owner_domain, isp_domain,
    latitude, longitude, timezone, utc_offset, china_region_code, china_city_code,
    china_district_code, china_admin_code, idd_code, country_code, continent_code,
    idc, base_station, country_code3, european_union, currency_code, currency_name,
    anycast, line, route, asn, area_code, usage_type,
}; district_info: DistrictInfo, asn_info: Vec<AsnInfo>);

macro_rules! database {
    ($name:ident) => {
        #[derive(Clone, Debug)]
        pub struct $name {
            reader: Reader,
        }

        impl $name {
            pub fn new(path: impl AsRef<Path>) -> Result<Self> {
                Ok(Self {
                    reader: Reader::new(path)?,
                })
            }

            pub fn from_bytes(body: impl AsRef<[u8]>) -> Result<Self> {
                Ok(Self {
                    reader: Reader::from_bytes(body)?,
                })
            }

            pub fn from_vec(body: Vec<u8>) -> Result<Self> {
                Ok(Self {
                    reader: Reader::from_vec(body)?,
                })
            }

            pub fn reload(&mut self, path: impl AsRef<Path>) -> Result<()> {
                self.reader.reload(path)
            }

            pub fn reload_from_bytes(&mut self, body: impl AsRef<[u8]>) -> Result<()> {
                self.reader.reload_from_bytes(body)
            }
        }

        impl Deref for $name {
            type Target = Reader;
            fn deref(&self) -> &Reader {
                &self.reader
            }
        }
    };
    ($name:ident, $info:ident) => {
        database!($name);
        impl $name {
            /// Typed result. Missing fields are empty; unknown fields are ignored.
            pub fn find_info(&self, addr: &str, language: &str) -> Result<$info> {
                Ok($info::from_map(&self.reader.find_map(addr, language)?))
            }
        }
    };
}

database!(City, CityInfo);
database!(Risk);

#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct RiskInfo {
    pub score: i64,
    pub behavior: String,
    pub country_code: String,
}

impl Risk {
    /// Risk databases use the CN language in the Go implementation.
    pub fn find_info(&self, addr: &str) -> Result<RiskInfo> {
        let map = self.reader.find_map(addr, "CN")?;
        Ok(RiskInfo {
            score: map.get("score").and_then(|s| s.parse().ok()).unwrap_or(0),
            behavior: map.get("behavior").copied().unwrap_or("").to_owned(),
            country_code: map.get("country_code").copied().unwrap_or("").to_owned(),
        })
    }
}
