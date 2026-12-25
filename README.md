# minikv

Key-value store sederhana berbasis **append-only log** yang mampu pulih setelah restart (Rust murni, tanpa dependensi eksternal).

## Fitur
- Operasi dasar `set`, `get`, `del`, dan `keys`.
- Persistensi menggunakan **append-only log** dengan encoding hex (aman untuk spasi dan newline).
- Pemulihan otomatis saat aplikasi dibuka kembali.
- Perintah `compact` untuk memadatkan ukuran file log.

## Cara Instal
Pastikan Rust (Cargo) sudah terpasang.

```bash
cd 06-minikv
cargo build --release
```

## Contoh Pakai
```bash
cargo run -- --file data.kv set nama "Budi"
cargo run -- --file data.kv get nama
cargo run -- --file data.kv keys
cargo run -- --file data.kv del nama
cargo run -- --file data.kv compact
```

Menjalankan unit test:
```bash
cargo test
```
