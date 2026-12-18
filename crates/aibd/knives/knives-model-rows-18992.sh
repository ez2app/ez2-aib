#!/usr/bin/env bash
# aib-knives: os=any
# LV1–LV19, LJ1–LJ8, XA1–XA29, XB1–XB22 (model_seen.rs, seat_skills.rs, workspace.rs; 18992 12-18; 9ad07 r46 go, Andy 「沒有帶出
# 數字版號，這非常重要」; afb95 H1–H4): each name the brand's CLI's own list gives (claude's
# `initialize` models) shows what it runs, from the latest logged-in seat start of the account a new
# seat takes; a name the list no longer gives is unknown again; an unchanged row keeps its time;
# the newer of a seat's own line and the list wins, a tie the seat's; `default` and rows of another
# shape are left out; no login makes every row unknown; nothing but the version body reads the
# list; the file reads the list back. Each rule, broken, turns its own test red. Run from the repo
# root.
set -euo pipefail
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
lv() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::the_clis_own_list_fills_each_row_and_follows_the_latest_list \
        -- cargo test -p aibd --locked --lib model_seen::tests::the_clis_own_list_fills_each_row_and_follows_the_latest_list; }
la() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::a_list_is_its_accounts_of_its_shape_and_only_from_a_login \
        -- cargo test -p aibd --locked --lib model_seen::tests::a_list_is_its_accounts_of_its_shape_and_only_from_a_login; }
lj() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::every_list_left_unshown_says_why \
        -- cargo test -p aibd --locked --lib model_seen::tests::every_list_left_unshown_says_why; }
lk() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail seat_skills::tests::a_login_is_read_from_the_answers_account_and_a_logged_out_one_never_passes \
        -- cargo test -p aibd --locked --lib seat_skills::tests::a_login_is_read_from_the_answers_account_and_a_logged_out_one_never_passes; }
lc() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::a_refused_login_says_which_listed_account_fields_were_there \
        -- cargo test -p aibd --locked --lib model_seen::tests::a_refused_login_says_which_listed_account_fields_were_there; }
lr() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::a_row_the_answer_reading_leaves_out_is_said_by_its_name_only \
        -- cargo test -p aibd --locked --lib model_seen::tests::a_row_the_answer_reading_leaves_out_is_said_by_its_name_only; }
lw() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::the_model_a_seat_is_set_to_shows_its_version_from_the_clis_own_row \
        -- cargo test -p aibd --locked --lib model_seen::tests::the_model_a_seat_is_set_to_shows_its_version_from_the_clis_own_row; }
ld() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::an_account_with_no_list_shows_no_other_accounts_default \
        -- cargo test -p aibd --locked --lib model_seen::tests::an_account_with_no_list_shows_no_other_accounts_default; }
lb() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail seat_skills::tests::an_answer_is_the_list_of_the_account_the_seat_was_opened_on \
        -- cargo test -p aibd --locked --lib seat_skills::tests::an_answer_is_the_list_of_the_account_the_seat_was_opened_on; }
lo() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::only_the_version_body_reads_the_clis_list \
        -- cargo test -p aibd --locked --lib model_seen::tests::only_the_version_body_reads_the_clis_list; }
# LV3 the list's `default` is kept as a row (red on listed_names)
lv crates/aibd/src/model_seen.rs '            if name == LIST_DEFAULT || !list_row_ok(brand, name, id) || now.len() >= MAX_OPENED {' \
   '            if (name == LIST_DEFAULT && false) || !list_row_ok(brand, name, id) || now.len() >= MAX_OPENED {'
# LV4 a row of another shape is kept (red on listed_names)
lv crates/aibd/src/model_seen.rs '            if name == LIST_DEFAULT || !list_row_ok(brand, name, id) || now.len() >= MAX_OPENED {' \
   '            if name == LIST_DEFAULT || (!list_row_ok(brand, name, id) && false) || now.len() >= MAX_OPENED {'
# LV5 the list is not shown (red on list_not_shown)
lv crates/aibd/src/model_seen.rs '    let listed = b.cli_list.get(name).map(|s| (s, SEEN_CLI_LIST));' \
   '    let listed = b.cli_list.get(name).map(|s| (s, SEEN_CLI_LIST)).filter(|_| false);'
# LV6 a tie goes to the list (red on tie_went_to_list)
lv crates/aibd/src/model_seen.rs '        (Some(x), Some(y)) => Some(if y.0.at > x.0.at { y } else { x }),' \
   '        (Some(x), Some(y)) => Some(if y.0.at >= x.0.at { y } else { x }),'
# LV7 a seat's line wins however old (red on older_seat_line_won)
lv crates/aibd/src/model_seen.rs '        (Some(x), Some(y)) => Some(if y.0.at > x.0.at { y } else { x }),' \
   '        (Some(x), Some(y)) => Some(if y.0.at > x.0.at && false { y } else { x }),'
# LV13 (H3) a name past 32 is kept (red on odd_row_kept)
la crates/aibd/src/model_seen.rs '    (1..=32).contains(&s.len())' '    (1..=33).contains(&s.len())'
# LV14 (H3) a claude id past 60 is kept (red on odd_row_kept)
la crates/aibd/src/model_seen.rs '        (1..=60).contains(&r.len())' '        (1..=61).contains(&r.len())'
# LV15 (H3) a claude row of another brand's id is kept (red on odd_row_kept)
la crates/aibd/src/model_seen.rs '    alias_shape(name) && plain(id) && (brand != "claude" || claude_id_shape(id))' \
   '    alias_shape(name) && plain(id) && (brand != "claude" || claude_id_shape(id) || true)'
# LV16 (H4) tokenSource none counts as logged in (red on logged_out_taken not_logged_in)
la crates/aibd/src/seat_skills.rs '        Some(Value::String(t)) if t == "none" => Err("not_logged_in"),' \
   '        Some(Value::String(t)) if t == "none" && false => Err("not_logged_in"),'
# LV17 (H4) an error answer counts (red on logged_out_taken error_answer)
la crates/aibd/src/seat_skills.rs '    if r.and_then(|r| r.get("subtype")).and_then(Value::as_str) != Some("success") {' \
   '    if r.and_then(|r| r.get("subtype")).and_then(Value::as_str) != Some("success") && false {'
# LV18 (H1) another file names the list (red on list_read_elsewhere)
lo crates/aibd/src/workspace.rs '        let hidden = seen.only_account(crate::account_relay::new_seat_account);' \
   '        let hidden = seen.only_account(crate::account_relay::new_seat_account); let _ = "SEEN_CLI_LIST";'
# LV19 (H4, 9ad07 12-18: never guessed; afb95 C5) a tokenSource that is not a string counts as logged in (red on logged_out_taken no_token_source)
la crates/aibd/src/seat_skills.rs '        Some(_) => Err("no_token_source"),' '        Some(_) => Ok(()),'
# LJ1–LJ8 (9ad07 12-18 pv8: a list left out is never silent; journal only, nothing shown changes)
# LJ2 a hidden list is not said (red on differs_not_said)
lj crates/aibd/src/model_seen.rs '                hidden.push((brand.clone(), why));' \
   '                if false { hidden.push((brand.clone(), why)); }'
# LJ3 a hidden list is journalled at each page read (red on said_each_read)
lj crates/aibd/src/model_seen.rs '        .filter(|(b, why)| said.insert(b.clone(), *why) != Some(*why))' \
   '        .filter(|(b, why)| said.insert(b.clone(), *why) != Some(*why) || true)'
# LJ4 a list shown again then hidden again is not said again (red on hidden_again_not_said)
lj crates/aibd/src/model_seen.rs '    said.retain(|b, _| hidden.iter().any(|(h, _)| h == b));' \
   '    said.retain(|b, _| hidden.iter().any(|(h, _)| h == b) || true);'
# LJ5 a row left out for its shape is not said (red on dropped_row_not_said)
lj crates/aibd/src/model_seen.rs '        .filter(|(n, id)| n != LIST_DEFAULT && !list_row_ok(brand, n, id))' \
   '        .filter(|(n, id)| n != LIST_DEFAULT && !list_row_ok(brand, n, id) && false)'
# LJ7 rows left out are not capped (red on dropped_not_capped)
lj crates/aibd/src/model_seen.rs '        .take(MAX_DROPPED_JOURNAL)' '        .take(MAX_DROPPED_JOURNAL + 1)'
# LJ8 a list not believed is silent (red on not_believed_silent)
lj crates/aibd/src/model_seen.rs '            vec![line]' '            vec![line].into_iter().filter(|_| false).collect()'
# r46 per account (DESIGN-model-rows-per-account r2; afb95 REVIEW r1 M1–M4, N1, N2). Old ids now:
# LV1 LV2 LV8 LV9 re-anchored on the account's list; LV10 → XA1; LV11 → XA2 + XA3 (both ways);
# LV12 → XA4; LJ1 re-anchored; LJ6 → XA5 (the alias table).
lm() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::models_of_answers_one_account_and_never_its_code \
        -- cargo test -p aibd --locked --lib model_seen::tests::models_of_answers_one_account_and_never_its_code; }
lg() { python3 -I scripts/knife.py "$1" "$2" "$3" \
        --expect-fail model_seen::tests::models_of_is_read_from_the_built_in_page_only \
        -- cargo test -p aibd --locked --lib model_seen::tests::models_of_is_read_from_the_built_in_page_only; }
# LV1 a name the account's list no longer gives keeps its old id (red on dropped_row_kept)
lv crates/aibd/src/model_seen.rs '        a.list = now;' '        a.list.extend(now);'
# LV2 an unchanged row's time moves with each list (red on unchanged_row_time_moved)
lv crates/aibd/src/model_seen.rs '            let kept = a.list.get(name).filter(|s| s.id == *id).cloned();' \
   '            let kept = a.list.get(name).filter(|s| s.id == *id && false).cloned();'
# LV8 the file is read back without the accounts' lists (red on listed_not_read_back)
lv crates/aibd/src/model_seen.rs '                list: rows(a.list),' \
   '                list: rows(a.list).into_iter().filter(|_| false).collect(),'
# LV9 another brand's list is kept (red on other_brand_kept)
lv crates/aibd/src/model_seen.rs $'        if !aib_seatopen::AIB2_BRANDS.contains(&brand) {\n            return false;\n        }\n        let Some(by) = by.filter(|a| account_shape(a)) else {\n            return false;\n        };\n        let b = self' \
   $'        if !aib_seatopen::AIB2_BRANDS.contains(&brand) && false {\n            return false;\n        }\n        let Some(by) = by.filter(|a| account_shape(a)) else {\n            return false;\n        };\n        let b = self'
# LJ1 a list hidden for no account says account_not_listed (red on none_now_not_said)
lj crates/aibd/src/model_seen.rs '                    let why = if now.is_none() {' '                    let why = if now.is_none() && false {'
# XA1 (was LV10) another account's start writes over the first's list (red on other_account_overwrote)
la crates/aibd/src/model_seen.rs '        let a = b.accounts.entry(by.to_owned()).or_default();' \
   '        let a = b.accounts.entry("claude:first".to_owned()).or_default(); let _ = by;'
# XA2 (was LV11) the version body shows another account's list (red on own_accounts_list_hidden)
la crates/aibd/src/model_seen.rs '            let Some(a) = now.as_ref().and_then(|k| b.accounts.get(k)) else {' \
   '            let Some(a) = now.as_ref().and_then(|k| b.accounts.get(k).filter(|_| false).or(b.accounts.values().next())) else {'
# XA3 (was LV11, the other way) the account's own list is not shown (red on own_accounts_list_hidden)
la crates/aibd/src/model_seen.rs '            b.cli_list = a.list.clone();' '            b.cli_list = BTreeMap::new(); let _ = &a.list;'
# XA4 (was LV12) no login keeps that account's rows (red on forget_kept_rows)
la crates/aibd/src/model_seen.rs $'        a.list.clear();\n        a.default = None;' $'        let _ = &a.list;\n        a.default = None;'
# XA5 (afb95 C2 N1, was LJ6) a name outside the alias table is journalled (red on dropped_row_not_said)
lj crates/aibd/src/model_seen.rs '    crate::model_list::CLAUDE_ALIASES.contains(&base)' \
   '    crate::model_list::CLAUDE_ALIASES.contains(&base) || alias_shape(n)'
# XA6 (afb95 M1) a list with no account is written (red on no_account_written)
la crates/aibd/src/model_seen.rs $'        let Some(by) = by.filter(|a| account_shape(a)) else {\n            return false;\n        };\n        let b = self' \
   $'        let Some(by) = by.filter(|a| account_shape(a)).or(Some("claude:none")) else {\n            return false;\n        };\n        let b = self'
# XA7 a ninth account is kept (red on ninth_kept)
la crates/aibd/src/model_seen.rs '        while b.accounts.len() > MAX_ACCOUNTS {' '        while b.accounts.len() > MAX_ACCOUNTS + 1 {'
# XA8 the most recently heard account goes first (red on oldest_not_evicted)
la crates/aibd/src/model_seen.rs $'            let oldest = b\n                .accounts\n                .iter()\n                .min_by(' \
   $'            let oldest = b\n                .accounts\n                .iter()\n                .max_by('
# XA9 (afb95 M1) a refusal with no account is written (red on refused_without_account)
la crates/aibd/src/model_seen.rs $'        let Some(by) = by.filter(|a| account_shape(a)) else {\n            return false;\n        };\n        let a = self' \
   $'        let Some(by) = by.filter(|a| account_shape(a)).or(Some("claude:none")) else {\n            return false;\n        };\n        let a = self'
# XA10 a refusal's why is any text (red on odd_why_kept)
la crates/aibd/src/model_seen.rs '|| !GONE_WHYS.contains(&why)' '|| (!GONE_WHYS.contains(&why) && false)'
# XA11 (afb95 M2) a file's odd account key is read (red on odd_account_kept)
la crates/aibd/src/model_seen.rs '        .filter(|(k, a)| account_shape(k) && time_shape(&a.at))' \
   '        .filter(|(k, a)| (account_shape(k) || true) && time_shape(&a.at))'
# XA12 (afb95 M2) a file's odd why is read (red on odd_why_read)
la crates/aibd/src/model_seen.rs '                        plain(m) && GONE_WHYS.contains(&g.id.as_str()) && time_shape(&g.at)' \
   '                        plain(m) && (GONE_WHYS.contains(&g.id.as_str()) || true) && time_shape(&g.at)'
# XA13 (afb95 N1) a file of before writes over an account heard later (red on old_over_newer)
la crates/aibd/src/model_seen.rs '        if a.list.is_empty() || heard > a.at {' '        if a.list.is_empty() || heard > a.at || true {'
# XA14 (afb95 N1) a newer file of before is not read in (red on newer_old_list_lost)
la crates/aibd/src/model_seen.rs '        if a.list.is_empty() || heard > a.at {' '        if a.list.is_empty() || (heard > a.at && false) {'
# XA15 a file of before with no account is read into one (red on old_list_no_account_kept)
la crates/aibd/src/model_seen.rs '    if let (Some(by), false) = (old_by.filter(|a| account_shape(a)), old.is_empty()) {' \
   '    if let (Some(by), false) = (old_by.filter(|a| account_shape(a)).or(Some("claude:x".to_owned())), old.is_empty()) {'
# XA16 (afb95 M3) models_of answers another account's list (red on other_account_shown)
lm crates/aibd/src/model_seen.rs '    let Some(a) = seen.brands.get(brand).and_then(|b| b.accounts.get(by)) else {' \
   '    let Some(a) = seen.brands.get(brand).and_then(|b| b.accounts.get(by).or(b.accounts.values().next())) else {'
# XA17 (afb95 M3) models_of names the account's code (red on account_code_shown)
lm crates/aibd/src/model_seen.rs '    let mut out = json!({"brand": brand, "account": {"label": label}, "models": []});' \
   '    let mut out = json!({"brand": brand, "account": {"label": label, "id": by}, "models": []});'
# XA18 a refused model the list does not name is not answered (red on rows_missing)
lm crates/aibd/src/model_seen.rs '        if !named {' '        if !named && false {'
# XA19 (afb95 M4: grey only) a refused row is not greyed (red on refusal_not_greyed)
lm crates/aibd/src/model_seen.rs '"unavailable": gone.is_some()});' '"unavailable": gone.is_some() && false});'
# XA20 (afb95 M3) models_of takes a seat and a brand at once (red on odd_ask_taken)
lm crates/aibd/src/model_seen.rs '        (Some(seat), None) => Ok(ModelsOf::Seat(seat)),' '        (Some(seat), _) => Ok(ModelsOf::Seat(seat)),'
# XA21 (afb95 M3) a user folder's page reads a seat's models (red on user_page_not_refused)
lg crates/aibd/src/seat_input.rs '            let models_to_another_page = !page_reads_accounts(&page).await;' \
   '            let models_to_another_page = !page_reads_accounts(&page).await && false;'
# XA24 (afb95 R1) a preview page reads an account's label (red on preview_or_carried_reads_labels)
lg crates/aibd/src/seat_input.rs '    !page.preview && !page.carried && !held_as_user_page(page).await' \
   '    (!page.preview || true) && !page.carried && !held_as_user_page(page).await'
# XA25 (afb95 R1) a carried page reads an account's label (red on preview_or_carried_reads_labels)
lg crates/aibd/src/seat_input.rs '    !page.preview && !page.carried && !held_as_user_page(page).await' \
   '    !page.preview && (!page.carried || true) && !held_as_user_page(page).await'
# XA22 (afb95 r2 (1)) a seat's view keeps the brand's default when its account listed none (red on brand_default_borrowed)
lm crates/aibd/src/model_seen.rs '            b.default_said = a.default.clone();' \
   '            b.default_said = a.default.clone().or(b.default_said.clone());'
# XA23 (afb95 r2 (1)) models_of does not say why an account has no default (red on no_default_not_said)
lm crates/aibd/src/model_seen.rs '        None => out["default_why"] = json!(WHY_NO_DEFAULT),' \
   '        None => out["default_why"] = json!(WHY_NO_DEFAULT.get(..0)),'
# XA26 (afb95 R2) a new seat's account with no list shows the brand's default another account wrote (red on other_accounts_default_shown)
ld crates/aibd/src/model_seen.rs '                    b.default_said = None;' '                    b.default_said = b.default_said.take();'
# XA27 (afb95 R2) an account with only a default row is not counted as listed (red on other_accounts_default_shown)
ld crates/aibd/src/model_seen.rs '                    .any(|a| !a.list.is_empty() || a.default.is_some())' \
   '                    .any(|a| !a.list.is_empty() || a.default.is_some() && false)'
# XA28 (afb95 R3) the list goes to the account the book says now (red on list_to_the_books_account)
lb crates/aibd/src/seat_skills.rs '        .and_then(|a| a.by.clone())' \
   '        .and_then(|a| a.by.clone().and(crate::account_relay::seat_account_id(session)))'
# XA29 (afb95 R3) the answer's list is written to the book's account (red on list_to_the_books_account)
lb crates/aibd/src/seat_skills.rs '    let by = opened_on(session);' \
   '    let by = opened_on(session).and(crate::usage::board().seat_of(session).and_then(|seat| crate::account_relay::seat_account_id(&seat)));'
# XB1–XB9 (pv8 18992 FACTS-pv8-real-model-list 12-18: a real login gives no tokenSource; afb95 H4 kept)
# XB1 an answer with no account object counts as logged in (red on logged_out_taken no_account)
lk crates/aibd/src/seat_skills.rs '        None => Err("no_account"),' '        None => Ok(()),'
# XB2 no tokenSource and nothing naming the account counts (red on logged_out_taken no_token_source)
lk crates/aibd/src/seat_skills.rs '            if named {' '            if named || true {'
# XB3 an empty word names the account (red on logged_out_taken no_token_source)
lk crates/aibd/src/seat_skills.rs '        .is_some_and(|w| !w.is_empty() && w != "none")' '        .is_some_and(|w| w != "none")'
# XB4 apiProvider names the account (red on logged_out_taken no_token_source)
lk crates/aibd/src/seat_skills.rs 'const LOGIN_FIELDS: [&str; 4] = ["subscriptionType", "email", "apiKeySource", "organization"];' \
   'const LOGIN_FIELDS: [&str; 5] = ["subscriptionType", "email", "apiKeySource", "organization", "apiProvider"];'
# XB5 the real logged-in shape (no tokenSource, account named) is refused (red on login_not_taken real_shape)
lk crates/aibd/src/seat_skills.rs '            let named = LOGIN_FIELDS.iter().any(|f| present(account.get(*f)));' \
   '            let named = LOGIN_FIELDS.iter().any(|f| present(account.get(*f)) && false);'
# XB6–XB9 (afb95 REVIEW-H4-login-shape-pv8 C5: both ways)
# XB6 tokenSource none with a subscriptionType counts as logged in (red on logged_out_taken not_logged_in)
lk crates/aibd/src/seat_skills.rs '        Some(Value::String(t)) if t == "none" => Err("not_logged_in"),' \
   '        Some(Value::String(t)) if t == "none" && !account.contains_key("subscriptionType") => Err("not_logged_in"),'
# XB7 an empty tokenSource counts as logged in (red on logged_out_taken no_token_source)
lk crates/aibd/src/seat_skills.rs '        Some(Value::String(_)) => Err("no_token_source"),' '        Some(Value::String(_)) => Ok(()),'
# XB8 a non-string tokenSource counts as logged in (red on logged_out_taken no_token_source)
lk crates/aibd/src/seat_skills.rs '        Some(_) => Err("no_token_source"),' '        Some(_) => Ok(()),'
# XB9 a field saying none names the account (red on logged_out_taken no_token_source)
lk crates/aibd/src/seat_skills.rs '        .is_some_and(|w| !w.is_empty() && w != "none")' '        .is_some_and(|w| !w.is_empty())'
# XB10–XB13 (afb95 REVIEW-H4-login-shape-pv8 C3, 9ad07 12-18: a refused list names its account fields, both ways)
# XB10 a refused list does not say its account fields (red on keys_not_said)
lc crates/aibd/src/model_seen.rs '            if why == "no_token_source" {' '            if why == "no_token_source" && false {'
# XB11 another why says the account fields (red on keys_on_another_why)
lc crates/aibd/src/model_seen.rs '            if why == "no_token_source" {' '            if why == "no_token_source" || why == "not_logged_in" {'
# XB12 a name off the fixed list is said (red on odd_key_or_value_journalled)
lc crates/aibd/src/seat_skills.rs 'const ACCOUNT_KEYS: [&str; 6] = [' 'const ACCOUNT_KEYS: [&str; 7] = ["zzOddKey",'
# XB13 a listed field there is not said (red on keys_not_said)
lc crates/aibd/src/seat_skills.rs '        .filter(|k| account.contains_key(**k))' '        .filter(|k| account.contains_key(**k) && **k != "email")'
# XB14–XB18 (9ad07 pv8, FACTS-pv8-real-model-list r3 (d)1: a row the answer's reading leaves out is said)
# XB14 a row of another shape is not said (red on left_out_not_named)
lr crates/aibd/src/seat_skills.rs '        if model_row_ok(m) && kept < MAX_MODELS {' '        if (model_row_ok(m) || true) && kept < MAX_MODELS {'
# XB15 a row past the most kept is not said (red on left_out_not_named)
lr crates/aibd/src/seat_skills.rs '        if model_row_ok(m) && kept < MAX_MODELS {' '        if model_row_ok(m) && (kept < MAX_MODELS || true) {'
# XB16 a name that is not an alias is journalled (red on left_out_not_said)
lr crates/aibd/src/model_seen.rs '            let alias = if alias_shape(n) { n.as_str() } else { "" };' \
   '            let alias = if alias_shape(n) || true { n.as_str() } else { "" };'
# XB17 rows said are not capped (red on left_out_not_capped)
lr crates/aibd/src/model_seen.rs '    names[..names.len().min(MAX_DROPPED_JOURNAL)]' '    names[..names.len().min(MAX_DROPPED_JOURNAL + 9)]'
# XB18 an answer's rows left out are not journalled (red on left_out_not_said)
lr crates/aibd/src/seat_skills.rs '    crate::model_seen::rows_left_out("claude", &models_left_out(&v));' \
   '    crate::model_seen::rows_left_out("claude", &models_left_out(&v)[..0]);'
# XB19–XB22 (9ad07 pv8 12-18: the model a seat is set to shows its version from the CLI's own row)
# XB19 a row already listed is added again (red on set_row_added_twice; afb95 REVIEW-r45pv8c9 R1)
lw crates/aibd/src/model_seen.rs '            let listed = models.iter().any(|m| m["id"] == id.as_str());' \
   '            let listed = models.iter().any(|m| m["id"] == id.as_str()) && false;'
# XB20 an id the CLI resolved to another is added (red on set_row_missing_or_extra)
lw crates/aibd/src/model_seen.rs '            let Some(s) = b.cli_list.get(id).filter(|s| s.id == *id && !listed) else {' \
   '            let Some(s) = b.cli_list.get(id).filter(|s| (s.id == *id || true) && !listed) else {'
# XB21 the row is not marked as one a seat uses (red on set_row_not_marked_used)
lw crates/aibd/src/model_seen.rs '                "seen_id": s.id, "seen_at": s.at, "seen_source": SEEN_CLI_LIST, "used": true}));' \
   '                "seen_id": s.id, "seen_at": s.at, "seen_source": SEEN_CLI_LIST, "used": false}));'
# XB22 the version body does not add the rows (red on set_row_missing_or_extra)
lw crates/aibd/src/workspace.rs '    crate::model_seen::add_set_rows(&mut body, &seen, &used);' \
   '    crate::model_seen::add_set_rows(&mut body, &seen, &Default::default());'
