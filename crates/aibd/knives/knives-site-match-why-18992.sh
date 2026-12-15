#!/usr/bin/env bash
# aib-knives: os=unix
# aib-knives: job=rust
# Why the entry's list of sites did not read (18992 12-11, 5b560: site_logs / site_status 400 site_match_unread at
# 20:02 could not be told apart): each way has its own word in aibd.log, the page still reads site_match_unread.
# Each knife, put in, must turn its test red. Run from the repo root.
set -eu
umask 022  # S88: self-hosted runners start at 077; knives must see the mode GitHub runners give (022)
mw() { python3 -I scripts/knife.py crates/aibd/src/site_seat.rs "$1" "$2" --expect-fail "site_seat::tests::$3" \
         -- cargo test -p aibd --locked --lib "site_seat::tests::$3"; }
# two ways under one word again
mw '            Unread::NotJson => "entry_not_json",' \
   '            Unread::NotJson => "entry_rc", // knife' \
   why_the_entrys_list_did_not_read_is_told_apart
# a row's hosts told as a row's site
mw '            .ok_or(Miss::Unread(Unread::OddHosts, Some(i)))?' \
   '            .ok_or(Miss::Unread(Unread::OddSite, Some(i)))? // knife' \
   why_the_entrys_list_did_not_read_is_told_apart
# the row's place lost
mw '            .ok_or(Miss::Unread(Unread::OddSite, Some(i)))?;' \
   '            .ok_or(Miss::Unread(Unread::OddSite, None))?; // knife' \
   why_the_entrys_list_did_not_read_is_told_apart
# the page given the log's word instead of site_match_unread
mw '            Err(MAP_UNREAD) // the page reads one word, whatever the reason' \
   '            Err(why.word()) // knife' \
   why_the_entrys_list_did_not_read_is_told_apart
