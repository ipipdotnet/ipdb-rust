use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, fs, net::IpAddr, path::Path, sync::Arc};

pub const IPV4: u16 = 0x01;
pub const IPV6: u16 = 0x02;

/// IPDB JSON header. Language offsets count tab-separated fields, not bytes.
#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct MetaData {
    pub build: i64,
    pub ip_version: u16,
    pub languages: BTreeMap<String, usize>,
    pub node_count: u32,
    pub total_size: usize,
    pub fields: Vec<String>,
}

/// In-memory reader. Clones share the immutable file bytes.
///
/// Queries borrow strings from the database and require no locks. Reloading
/// requires `&mut self` and only replaces the old database after a successful load.
#[derive(Clone, Debug)]
pub struct Reader {
    meta: MetaData,
    body: Arc<[u8]>,
    data_start: usize,
    tree_size: usize,
    v4_offset: u32,
}

impl Reader {
    pub fn new(path: impl AsRef<Path>) -> Result<Self> {
        Self::from_vec(fs::read(path)?)
    }

    /// Copies the supplied file bytes so the caller may reuse its buffer.
    pub fn from_bytes(body: impl AsRef<[u8]>) -> Result<Self> {
        Self::from_vec(body.as_ref().to_vec())
    }

    /// Takes ownership of the supplied file bytes.
    pub fn from_vec(body: Vec<u8>) -> Result<Self> {
        let header = body.get(..4).ok_or(Error::FileSize)?;
        let meta_length = u32::from_be_bytes(header.try_into().unwrap()) as usize;
        let data_start = 4usize.checked_add(meta_length).ok_or(Error::FileSize)?;
        let meta: MetaData =
            serde_json::from_slice(body.get(4..data_start).ok_or(Error::FileSize)?)?;
        if data_start.checked_add(meta.total_size) != Some(body.len()) {
            return Err(Error::FileSize);
        }
        let tree_size = (meta.node_count as usize)
            .checked_mul(8)
            .ok_or(Error::MetaData)?;
        if meta.languages.is_empty()
            || meta.fields.is_empty()
            || meta.node_count == 0
            || meta.ip_version & (IPV4 | IPV6) == 0
            || tree_size > meta.total_size
            || meta
                .languages
                .values()
                .any(|off| off.checked_add(meta.fields.len()).is_none())
        {
            return Err(Error::MetaData);
        }
        let mut db = Self {
            meta,
            body: body.into(),
            data_start,
            tree_size,
            v4_offset: 0,
        };
        // IPv4 is stored below the IPv4-mapped IPv6 prefix ::ffff:0:0/96.
        let mut node = 0;
        for bit in 0..96 {
            if node >= db.meta.node_count {
                break;
            }
            node = db.read_node(node, usize::from(bit >= 80))?;
        }
        db.v4_offset = node;
        Ok(db)
    }

    pub fn reload(&mut self, path: impl AsRef<Path>) -> Result<()> {
        *self = Self::new(path)?;
        Ok(())
    }

    pub fn reload_from_bytes(&mut self, body: impl AsRef<[u8]>) -> Result<()> {
        *self = Self::from_bytes(body)?;
        Ok(())
    }

    pub fn metadata(&self) -> &MetaData {
        &self.meta
    }

    pub fn is_ipv4(&self) -> bool {
        self.meta.ip_version & IPV4 != 0
    }

    pub fn is_ipv6(&self) -> bool {
        self.meta.ip_version & IPV6 != 0
    }

    /// Database build time in Unix seconds (UTC).
    pub fn build_time(&self) -> i64 {
        self.meta.build
    }

    /// Returns supported language codes in sorted order.
    pub fn languages(&self) -> Vec<&str> {
        self.meta.languages.keys().map(String::as_str).collect()
    }

    pub fn fields(&self) -> &[String] {
        &self.meta.fields
    }

    /// Returns fields in metadata order, borrowed from this reader.
    pub fn find(&self, addr: &str, language: &str) -> Result<Vec<&str>> {
        let off = *self
            .meta
            .languages
            .get(language)
            .ok_or(Error::UnsupportedLanguage)?;
        let ip = addr.parse().map_err(|_| Error::IpFormat)?;
        self.find_ip_with_offset(ip, off)
    }

    /// Lookup without parsing an IP string. Mapped IPv6 addresses use IPv4,
    /// matching Go's net.IP.To4 behavior.
    pub fn find_ip(&self, ip: IpAddr, language: &str) -> Result<Vec<&str>> {
        let off = *self
            .meta
            .languages
            .get(language)
            .ok_or(Error::UnsupportedLanguage)?;
        self.find_ip_with_offset(ip, off)
    }

    fn find_ip_with_offset(&self, ip: IpAddr, off: usize) -> Result<Vec<&str>> {
        let ip = match ip {
            IpAddr::V6(v6) => v6.to_ipv4_mapped().map(IpAddr::V4).unwrap_or(ip),
            _ => ip,
        };
        let node = match ip {
            IpAddr::V4(v4) => {
                if !self.is_ipv4() {
                    return Err(Error::UnsupportedIpv4);
                }
                self.search(&v4.octets(), self.v4_offset)?
            }
            IpAddr::V6(v6) => {
                if !self.is_ipv6() {
                    return Err(Error::UnsupportedIpv6);
                }
                self.search(&v6.octets(), 0)?
            }
        };
        let record = std::str::from_utf8(self.resolve(node)?).map_err(|_| Error::Database)?;
        let values: Vec<_> = record
            .split('\t')
            .skip(off)
            .take(self.meta.fields.len())
            .collect();
        if values.len() != self.meta.fields.len() {
            return Err(Error::Database);
        }
        Ok(values)
    }

    pub fn find_map<'a>(
        &'a self,
        addr: &str,
        language: &str,
    ) -> Result<BTreeMap<&'a str, &'a str>> {
        Ok(self
            .meta
            .fields
            .iter()
            .map(String::as_str)
            .zip(self.find(addr, language)?)
            .collect())
    }

    fn search(&self, ip: &[u8], mut node: u32) -> Result<u32> {
        for byte in ip {
            for shift in (0..8).rev() {
                if node > self.meta.node_count {
                    return Ok(node);
                }
                // node_count itself is the no-data sentinel, not a tree node.
                if node == self.meta.node_count {
                    return Err(Error::DataNotExists);
                }
                node = self.read_node(node, ((byte >> shift) & 1) as usize)?;
            }
        }
        if node > self.meta.node_count {
            Ok(node)
        } else {
            Err(Error::DataNotExists)
        }
    }

    fn read_node(&self, node: u32, branch: usize) -> Result<u32> {
        if node >= self.meta.node_count {
            return Err(Error::Database);
        }
        let offset = (node as usize)
            .checked_mul(8)
            .and_then(|off| off.checked_add(branch * 4))
            .ok_or(Error::Database)?;
        let bytes = self.data().get(offset..offset + 4).ok_or(Error::Database)?;
        Ok(u32::from_be_bytes(bytes.try_into().unwrap()))
    }

    fn resolve(&self, node: u32) -> Result<&[u8]> {
        let relative = node
            .checked_sub(self.meta.node_count)
            .ok_or(Error::Database)? as usize;
        let offset = self
            .tree_size
            .checked_add(relative)
            .ok_or(Error::Database)?;
        let header_end = offset.checked_add(2).ok_or(Error::Database)?;
        let header = self.data().get(offset..header_end).ok_or(Error::Database)?;
        let length = u16::from_be_bytes(header.try_into().unwrap()) as usize;
        let end = header_end.checked_add(length).ok_or(Error::Database)?;
        self.data().get(header_end..end).ok_or(Error::Database)
    }

    fn data(&self) -> &[u8] {
        &self.body[self.data_start..]
    }
}
