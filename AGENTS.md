# AGENTS — Indeks Cepat

1. Aturan engine Rust (AGENT-CORE): baca `AGENTS-CORE.md` sebelum menyentuh `rust/**`, `schemas/**`, `docs/contracts/**`, `docs/adr/0001-0099`, atau `.github/workflows/ci-rust.yml` + `ci-ffi-check.yml`.
2. Aturan UI (AGENT-UI): baca `AGENTS-UI.md` (oleh pemiliknya) sebelum menyentuh `app-android/**`, `windows/**`, `docs/adr/0100-0199`.
3. Master Prompt verbatim: `docs/prompts/PROMPT-AGENT-CORE.md` (jangan pernah diubah) dan `docs/prompts/PROMPT-AGENT-UI.md`.
4. Single source of truth API bersama: `docs/contracts/core-api-spec.md`, `docs/contracts/uniffi-contract.md`, `docs/contracts/events-and-errors.md`.
5. Status proyek, milestone, tag kontrak, blocker, dan handoff: issue `[COORDINATION] Status Board — AGENT-CORE & AGENT-UI`.
6. Keputusan arsitektural penting wajib jadi ADR di `docs/adr/` (0001–0099 core, 0100–0199 UI); jangan mengubah keputusan yang sudah diterima tanpa ADR baru.
7. Pemilik file: lihat matriks kepemilikan di Lampiran A §2.1 Master Prompt; dilarang mengedit file milik agen lain.
8. Semua build, test, lint, audit, dan cross-compile WAJIB di GitHub Actions — nol kompilasi lokal/sandbox (CORE-HC-01).
9. Sebelum merge: rebase ke `origin/main`, `ci-rust.yml` hijau pada commit terbaru, dan diff tidak menyentuh file AGENT-UI.
10. Klaim status apa pun harus berbasis bukti CI/pengujian segar; gunakan kategori status jujur di §26.3 Master Prompt.
