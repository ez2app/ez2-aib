#!/usr/bin/env bash
# aib-knives: os=unix
# GP1–GP9 GITHUB 推薦第一期資料面(DECISION-github-picks-ebab8-1128 r2 r3;IFACE-github-picks-data-c2f0b-1128
# r1;IFACE-picks-server-08de5-1128 r2):清單只收 40 碼 commit、網址要是它自己的 repo、下架的不列;
# 評分 1–5、短評不收隱形字元、我的檔有上限;每項目衍生金鑰;評分被簽位元組對伺服器。
# Every knife keeps the code warning-free (RUSTFLAGS -D warnings): it still uses each name, with a wrong value.
set -uo pipefail
umask 022
cd "$(git rev-parse --show-toplevel)" || exit 2
fail=0
pl() { python3 -I scripts/knife.py crates/aib-plugin/src/picks.rs "$1" "$2" --expect-fail "picks::tests::$3" \
        -- cargo test -p aib-plugin --locked --lib "picks::tests::$3" || fail=1; }
pp() { python3 -I scripts/knife.py crates/aibd/src/picks_page.rs "$1" "$2" --expect-fail "picks_page::tests::$3" \
        -- cargo test -p aibd --locked --lib "picks_page::tests::$3" || fail=1; }
ps() { python3 -I scripts/knife.py crates/aibd/src/picks_sign.rs "$1" "$2" --expect-fail "picks_sign::tests::$3" \
        -- cargo test -p aibd --locked --lib "picks_sign::tests::$3" || fail=1; }
# GP1 a branch name or a short sha is taken as a commit (T2)
pl '    s.len() == 40 && s.bytes().all(|b| matches!(b, b'"'"'0'"'"'..=b'"'"'9'"'"' | b'"'"'a'"'"'..=b'"'"'f'"'"'))' '    s.len() >= 4 && s.bytes().all(|b| b.is_ascii_alphanumeric())' a_list_with_one_thing_wrong_is_refused_whole
# GP2 an address on another host, or another repo's, is taken
pl '    HOSTS.iter().any(|h| url.strip_prefix(h) == Some(repo))' '    HOSTS.iter().any(|h| url.strip_prefix(h).is_some() || repo.is_empty())' a_list_with_one_thing_wrong_is_refused_whole
# GP3 a revoked pick is still listed
pl '            .filter(|p| self.revoked_for(&p.repo, &p.commit).is_none())' '            .filter(|p| self.revoked_for(&p.repo, &p.commit).is_none() || !p.repo.is_empty())' a_revoked_pick_is_not_listed
# GP4 a rating of 0 or 6 is kept
pp '                .filter(|s| (1..=5).contains(s))' '                .filter(|s| (0..=6).contains(s))' a_rating_and_tags_are_the_owners_own_and_checked
# GP5 a short review with a hidden character is kept (T3)
pp '        Value::String(s) if picks::text_ok(s, picks::NOTE_MAX) => Some(s.clone()),' '        Value::String(s) if !s.is_empty() => Some(s.clone()),' a_rating_and_tags_are_the_owners_own_and_checked
# GP6 the owner's file past its cap is read
pp '        Ok(n) if n as u64 > MAX_STORE => Err((StatusCode::CONFLICT, "picks_full")),' '        Ok(n) if n as u64 > MAX_STORE * 2 => Err((StatusCode::CONFLICT, "picks_full")),' the_owners_file_past_its_cap_or_a_link_is_not_read
# GP7 every item gets the same key (the server ties one computer's ratings together)
ps '    let info = format!("{ITEM_KEY_INFO}{item}");' '    let info = format!("{ITEM_KEY_INFO}{}", item.len());' each_item_has_its_own_key_and_keeps_it
# GP8 the nonce is signed in another encoding than the server's
ps '            &b64u(r.nonce),' '            &hex(r.nonce),' a_rating_is_signed_over_the_servers_own_bytes
# GP9 HMAC skips the inner pad (a look-alike, not RFC 2104)
ps '    inner.update(k.map(|b| b ^ 0x36));' '    inner.update(k.map(|b| b ^ 0x00));' hmac_and_hkdf_give_the_rfcs_own_answers
exit "$fail"
