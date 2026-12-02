//! Safe Rust implementation of the IPIP.net IPDB reader.
//!
//! ```no_run
//! use ipdb::City;
//! let db = City::new("city.ipdb")?;
//! let info = db.find_info("1.1.1.1", "CN")?;
//! println!("{} {} {}", info.country_name, info.region_name, info.city_name);
//! # Ok::<(), ipdb::Error>(())
//! ```
//!
//! Ported from https://github.com/ipipdotnet/ipdb-go (Apache-2.0).
//! The Rust port replaces unsafe access/reflection with checked reads and typed mapping.

mod error;
mod info;
mod reader;

pub use error::{Error, Result};
pub use info::*;
pub use reader::{IPV4, IPV6, MetaData, Reader};
