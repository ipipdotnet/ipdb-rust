# ipdb-rust

参考 [ipipdotnet/ipdb-go](https://github.com/ipipdotnet/ipdb-go) 实现的 Rust IPDB 读取库。
支持 IPv4、IPv6、IPv4-mapped IPv6、多语言、字段映射及结构化查询。

## 使用

在其他项目的 `Cargo.toml` 中添加（路径按实际位置修改）：

```toml
[dependencies]
ipdb-rust = { path = "../ipdb-rust" }
```

```rust
use ipdb::City;

fn main() -> Result<(), ipdb::Error> {
    let mut db = City::new("city.ipdb")?;
    println!("IPv4: {}, IPv6: {}", db.is_ipv4(), db.is_ipv6());
    println!("构建时间（UTC Unix 秒）: {}", db.build_time());
    println!("语言: {:?}, 字段: {:?}", db.languages(), db.fields());

    println!("{:?}", db.find("1.1.1.1", "CN")?);
    println!("{:?}", db.find_map("118.28.8.8", "CN")?);
    let info = db.find_info("127.0.0.1", "CN")?;
    println!("{} {} {}", info.country_name, info.region_name, info.city_name);

    db.reload("city.ipdb")?;
    Ok(())
}
```

命令行查询：

```text
cargo run --example lookup -- /path/to/city.ipdb 1.1.1.1 CN
```

## API 与 Go 的对应关系

| Go | Rust |
| --- | --- |
| `NewCity(path)` | `City::new(path)` |
| `NewCityFromBytes(bytes)` | `City::from_bytes(bytes)` |
| `NewRisk(path)` | `Risk::new(path)` |
| `Find(addr, language)` | `find(addr, language)`，返回 `Vec<&str>` |
| `FindMap(addr, language)` | `find_map(addr, language)`，返回 `BTreeMap<&str, &str>` |
| `FindInfo(addr, language)` | `find_info(addr, language)`，返回对应的 Info 结构 |
| `Risk.FindInfo(addr)` | `Risk::find_info(addr)`，固定使用 `CN` |
| `Reload(path)` | `reload(path)` |
| `IsIPv4 / IsIPv6` | `is_ipv4 / is_ipv6` |
| `BuildTime()` | `build_time()`，返回 UTC Unix 秒 `i64` |
| `Languages / Fields` | `languages / fields` |

通用 `Reader` 适用于任何字段布局。所有数据库类型均支持 `from_bytes`、
`from_vec`、`reload_from_bytes` 和 `find_ip(IpAddr, language)`。
Info 字段使用 snake_case，`AsnInfo` 的 JSON 标签与 Go 保持一致。

## 行为与安全

- 完整文件载入内存；`from_bytes` 复制输入，`from_vec` 接收所有权。
- `find` / `find_map` 的字符串借用数据库；`find_info` 返回独立拥有的数据。
- Reader 和数据库类型可 `Clone`，底层字节由 `Arc` 共享，可在线程间并发只读查询。
- 重新加载需要 `&mut self`；加载失败保留旧数据库，其他克隆仍使用原来的数据。
- 语言代码区分大小写，语言列表按字典序排列。
- 无效 IP、不支持的地址类型/语言、无数据、损坏记录返回明确的 `Error`。
- 检查文件长度、元数据、节点及记录边界，不使用 `unsafe`。
  加载时不逐一扫描所有记录，未查询记录的损坏可能在查询时才被发现。
- 与 Go 一致，结构化查询忽略未知字段，缺失字符串字段为空；
  City 的 `asn_info` / `district_info` 嵌套 JSON 无效时使用默认值；
  Risk 分数无法解析时为 0。
- 原版 `Download.SaveToFile` 是空实现，本库不提供下载器。
- 不支持原版的 District、IDC、BaseStation 数据库类型；City 中内嵌的 `district_info` 仍解析为 `DistrictInfo`。

## 验证

```text
cargo test --all-targets
cargo test --doc
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

测试包含人工构造的多语言、IPv6、嵌套 JSON、重新加载和损坏数据场景，
以及与 Go 原版结果逐项比对的兼容测试。兼容测试需要上游的 `city.free.ipdb`，
该文件不随仓库提供，下载方法见 `tests/fixtures/README.md`；文件缺失时自动跳过。

## 来源和许可

Apache-2.0。格式和 API 参考上游 Go 项目，Rust 版本重写了读取、
错误处理及结构映射逻辑。本仓库不分发任何 IP 数据库。
