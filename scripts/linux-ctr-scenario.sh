#!/bin/bash
# 90856 12-03:「rust (Linux) ctr」格的容器情境(.github/workflows/linux-ctr.yml 呼叫;PR #917)
# 審查:3e53b r2 可 0/0/0/0(REVIEW-linux-ctr-scenario-90856-3e53b-1203);r3 依 f163c REVIEW-pr917-linux-ctr-f163c-1203
#   L1(缺檔 / 紅寫 ::warning:: 與 summary.txt,早退前也寫)、L2(TESTS 可覆寫、預設加 seat_send_redeliver_dgrs)、N1(檔頭更新)。
# r4(run 47137886086 紅):工具鏈要裝 rust-toolchain.toml 列的 rustfmt / clippy(不然非 root 開跑時 rustup 要補裝、寫不進 /usr/local/rustup);
#   先 docker pull 基底,BASE-DIGEST 才印得出來。
# r5(f163c 23:3x 兩件待定):MODES 加 host = 直接在 runner 上跑(非容器、PID 1 是 systemd;取代原定的 orb ×3);
#   KNIVES = 要跑的刀檔(預設空);在 ctr 情境裡複製一份可寫的樹(不含 .git)跑,ctr 情境的測試有紅就不跑刀、不計咬。
# r6(f163c r5 L1):每個刀檔先抽出它用到的 cargo test 目標(--lib / --test X),在 ctr 跑一次未變種的基準,綠才跑那檔的刀。
# r7(f163c r6 L):刀基準紅與 KNIFE-RED 改打 ::error::(record 模式 job 仍 success,但 run 頁與摘要標紅)。
# r8(ebab8 12-04 00:36 定甲;f163c 三條件):KNOWN_RED_ctr = ctr 情境的已知紅清單,一行一項「測試名|panic 位置與訊息的正規式|來源 run + 判定」;
#   只在 ctr 情境、測試名與 panic 原文(thread 行起 4 行)都對上才算 KNOWN(印 ::warning::、不計紅);名單外、或 init / host 同支紅,照舊算紅;
#   名單裡的測試在 ctr 跑綠了 ⇒ ::error:: KNOWN-GREEN 叫人拿掉。刀基準只有已知紅時刀照跑,但咬在已知紅那支的刀判無效。
#   摘要第一行寫 BASELINE-RED / BASELINE-OK 與各計數(3e53b 12-04 00:2x:別讓綠勾藏紅;r9 改 OK / RED)。
# r9(ebab8 12-04 12:53 定 f163c 版 / 11:10):名單項是「可能紅」不是「必紅」—— 同一 job 內逐項數 ctr 紅幾次、綠幾次:
#   每次都綠且 ≥3 次 ⇒ ::error:: KNOWN-GREEN-ALL(計入 KNOWN_GREEN;EXPECT=green 時失敗,叫人拿掉);
#   有紅有綠 ⇒ ::warning:: KNOWN-FLAKY 紅 x/n,不計 OK / RED;全綠但 <3 次 ⇒ 只 ::notice::。
#   摘要第一行:RED_runs、BASELINE_RED_files、KNIFE_RED_files、KNOWN_GREEN 全 0 才印 OK;否則印 RED 並列出非 0 的項(例 RED runs=9)。
# r1 / r2:權杖前置三向、src 唯讀、chmod 只放寬 t / ch、BASE 可釘 digest、fetch 以外 --network none。
#
# 做什麼:在 ubuntu runner 上建一個測試映像(官方 rust:trixie + lld + jq + procps + 非 root 使用者 tester),
#   1. ctr  = 普通容器(PID 1 是 bash,不是 init;非 root;RUSTFLAGS=-D warnings)——同 90856 lin 收據的形狀
#   2. init = 同上加 docker run --init(PID 1 = docker-init/tini)當對照
#   每個情境跑 RUNS 次(預設 3):TESTS 裡每一支 --test(預設 linux_reaper、seat_bridge_dgrs、seat_send_redeliver_dgrs;
#   頭裡沒有該檔 ⇒ 印 SKIP-ABSENT,不算綠)。
#   每次先印 /proc/1/comm、id -u、nproc、df;紅的那次整份 --nocapture 原文(reason / diag)直接印進 job 紀錄。
#
# 估計(GitHub ubuntu-latest:4 vCPU、16 GB RAM、開工約 14 GB 空;數字是估的,第一次跑請照實回填):
#   磁碟:映像約 2.5 GB(rust:trixie 約 1.5 GB + 工具鏈 1.99.1 約 0.6 GB + apt)、CARGO_HOME 約 0.6 GB、
#         target 約 2–3 GB(lin 同兩支測試 CARGO_PROFILE_TEST_DEBUG=0 實量 t=2GB)⇒ 合計約 6 GB;起跑門檻 MIN_FREE_GB=8。
#   時間:建映像 2–4 分、fetch 約 1 分、冷編 aibd 兩支測試 10–15 分(lin 10 核較快,4 vCPU 估 1.5–2 倍)、
#         每次 linux_reaper 約 10–40 秒、seat_bridge_dgrs 約 10–60 秒 × 2 情境 × 3 次 ⇒ 合計約 18–30 分。
#
# 用法(在倉根):bash scripts/linux-ctr-scenario.sh
#   環境變數:SRC(倉根,預設 $GITHUB_WORKSPACE 或目前目錄)、RUNS(預設 3)、MODES(預設 "ctr init")、TESTS(空白分隔的 aibd 測試名)、
#             OUTDIR(預設 ${RUNNER_TEMP:-/tmp}/linux-ctr)、MIN_FREE_GB(預設 8)、
#             EXPECT=record(預設:只記錄、rc 0)| green(任一次紅、測試檔缺或刀沒咬 ⇒ rc 1,#910 + 信橋進主線後用)、
#             KNIVES(空白分隔的刀檔路徑,預設空;頭裡沒有的印 SKIP-ABSENT)、
#             KNOWN_RED_ctr(多行;每行「測試名|正規式|來源」,預設空)
# 退出碼:0 = 跑完(record)或全綠(green);1 = EXPECT=green 而有紅 / 缺檔;2 = 前置失敗(docker、磁碟、映像、編譯)。
set -u -o pipefail
# r9(c2f0b N1):名單計數用 declare -A,要 bash 4+;這支只在 runner 跑(Mac 的 /bin/bash 3.2 不行)
[ "${BASH_VERSINFO[0]:-0}" -ge 4 ] || { echo "linux-ctr-scenario.sh 要 bash 4+(現在 $BASH_VERSION);Mac 上請用 brew 的 bash" >&2; exit 2; }

SRC=${SRC:-${GITHUB_WORKSPACE:-$PWD}}
RUNS=${RUNS:-3}
MODES=${MODES:-ctr init}
OUTDIR=${OUTDIR:-${RUNNER_TEMP:-/tmp}/linux-ctr}
MIN_FREE_GB=${MIN_FREE_GB:-8}
EXPECT=${EXPECT:-record}
IMG=aib-ctr-tester:local
TESTS=${TESTS:-linux_reaper seat_bridge_dgrs seat_send_redeliver_dgrs}   # f163c L2:可覆寫;seat_send_redeliver_dgrs 是同型 Linux 紅一直沒被看到的那支
TAG=aib-ctr-$$

say() { echo "[ctr $(date -u "+%F %T UTC")] $*"; }
grp() { [ -n "${GITHUB_ACTIONS:-}" ] && echo "::group::$*" || echo "=== $*"; }
endgrp() { [ -n "${GITHUB_ACTIONS:-}" ] && echo "::endgroup::" || true; }
freegb() { df -Pk "$1" | awk 'NR==2{printf "%d", $4/1048576}'; }
die() { say "PRECHECK-FAIL $*"; exit 2; }

# 只清自己起的容器(名字帶本行程 pid),不碰別的
cleanup() { for c in $(docker ps -q --filter "name=$TAG-" 2>/dev/null); do docker kill "$c" >/dev/null 2>&1; done; }
trap cleanup EXIT

case $EXPECT in record|green) ;; *) die "EXPECT=$EXPECT(只收 record / green)";; esac
case $RUNS in ''|*[!0-9]*) die "RUNS=$RUNS 不是數字";; esac
for m in $MODES; do case $m in ctr|init|host) ;; *) die "MODES 裡的 $m 不認得(只收 ctr / init / host)";; esac; done
KNIVES=${KNIVES:-}
KNOWN_RED_ctr=${KNOWN_RED_ctr:-}
[ -f "$SRC/Cargo.toml" ] && [ -f "$SRC/rust-toolchain.toml" ] || die "SRC=$SRC 不是倉根"
command -v docker >/dev/null 2>&1 && docker info >/dev/null 2>&1 || die "docker 不能用"
# 3e53b M1:src 會掛進容器,checkout 若留了權杖(persist-credentials 預設 true ⇒ .git/config 的 http.*.extraheader)就停;不印值
# 3e53b r1 N1:三向 —— rc 0 有權杖 ⇒ 停;rc 1 沒有 ⇒ 過;其他(例:dubious ownership rc 128、不是 git 倉)⇒ 停「無法確認」
git -C "$SRC" config --local --get-regexp '^http\..*\.extraheader$' >/dev/null 2>&1; xr=$?
case $xr in
  0) die "checkout 留了權杖(.git/config 有 extraheader;接線要 persist-credentials: false)";;
  1) ;;
  *) die "讀不到 $SRC 的 .git/config(git rc=$xr),無法確認有沒有權杖";;
esac

mkdir -p "$OUTDIR/t" "$OUTDIR/ch" "$OUTDIR/logs" || die "建 $OUTDIR 失敗"
HEAD=$(git -C "$SRC" rev-parse HEAD 2>/dev/null || echo unknown)
TC=$(awk -F'"' '/^channel *=/{print $2; exit}' "$SRC/rust-toolchain.toml")
[ -n "$TC" ] || die "rust-toolchain.toml 讀不到 channel"
f=$(freegb "$OUTDIR"); say "HEAD=$HEAD toolchain=$TC free=${f}GB runs=$RUNS modes='$MODES' expect=$EXPECT"
[ "$f" -ge "$MIN_FREE_GB" ] || die "磁碟 ${f}GB < ${MIN_FREE_GB}GB"

# 這顆頭有哪幾支(沒有的記 SKIP-ABSENT)
PRESENT=""; ABSENT=""
for t in $TESTS; do
  if [ -f "$SRC/crates/aibd/tests/$t.rs" ]; then PRESENT="$PRESENT $t"; else ABSENT="$ABSENT $t"; say "SKIP-ABSENT $t(這顆頭沒有 crates/aibd/tests/$t.rs;不算綠)"; fi
done
# f163c L1:缺檔 / 紅在 record 模式也綠,所以一律寫 ::warning:: 與 summary.txt,別讓「格綠」被讀成「Linux 綠」
warn() { [ -n "${GITHUB_ACTIONS:-}" ] && echo "::warning::$*"; echo "WARNING $*" >> "$OUTDIR/summary.txt"; }
# 刀那段的紅(基準紅 / 沒全咬)用 ::error:: 標在 run 頁上;record 模式 job 仍是 success(格不擋),綠勾旁看得到紅(f163c r6 L)
err() { [ -n "${GITHUB_ACTIONS:-}" ] && echo "::error::$*"; echo "ERROR $*" >> "$OUTDIR/summary.txt"; }
: > "$OUTDIR/summary.txt"
# r8 已知紅:KNOWN 行進摘要 + ::warning::;KNOWN-GREEN 用 err
KNOWN_TOTAL=0; KNOWN_GREEN=0
declare -A KN_RED=() KN_OK=()   # r9:名單項整輪(ctr)紅 / 綠次數
notice() { [ -n "${GITHUB_ACTIONS:-}" ] && echo "::notice::$*"; echo "NOTICE $*" >> "$OUTDIR/summary.txt"; }
known() { [ -n "${GITHUB_ACTIONS:-}" ] && echo "::warning::KNOWN $*"; echo "KNOWN $*" >> "$OUTDIR/summary.txt"; KNOWN_TOTAL=$((KNOWN_TOTAL+1)); }
# classify <mode> <log> <rc>:把這份紀錄的紅分成已知 / 未知。設 UNK(未知紅數)、KNOWN_NAMES(這份裡對上的已知紅測試名)
#   只有 mode=ctr 才查名單;rc≠0 卻沒有任何 FAILED 行(編譯錯、逾時…)⇒ 一律算未知
classify() {
  local mode=$1 L=$2 rc=$3 f k pat src hit win fails
  UNK=0; KNOWN_NAMES=""
  fails=$(grep -E '^test .* FAILED$' "$L" | awk '{print $2}' | sort -u)
  for f in $fails; do
    hit=""
    if [ "$mode" = ctr ] && [ -n "$KNOWN_RED_ctr" ]; then
      win=$(grep -F -m1 -A3 "thread '$f' (" "$L" | tr '\n' ' ')
      while IFS='|' read -r k pat src; do
        [ -n "$k" ] && [ "$k" = "$f" ] || continue
        if printf '%s' "$win" | grep -qE -- "$pat"; then hit=${src:-來源沒寫}; break; fi
      done <<< "$KNOWN_RED_ctr"
    fi
    if [ -n "$hit" ]; then KNOWN_NAMES="$KNOWN_NAMES $f"; KN_RED[$f]=$(( ${KN_RED[$f]:-0} + 1 )); known "mode=$mode $f(${L##*/}):$hit"; else UNK=$((UNK+1)); fi
  done
  [ "$rc" -ne 0 ] && [ -z "$fails" ] && UNK=1
  # r9:名單裡的測試在 ctr 這份跑綠 ⇒ 記一次綠;判定在最後(known_green_verdict)
  if [ "$mode" = ctr ] && [ -n "$KNOWN_RED_ctr" ]; then
    while IFS='|' read -r k pat src; do
      [ -n "$k" ] || continue
      if grep -qE "^test $k \.\.\. ok$" "$L"; then KN_OK[$k]=$(( ${KN_OK[$k]:-0} + 1 )); fi
    done <<< "$KNOWN_RED_ctr"
  fi
  return 0
}
[ -n "$ABSENT" ] && warn "SKIP-ABSENT:$ABSENT(這顆頭沒有這些測試檔,沒跑;不是綠)"
[ -n "$PRESENT" ] || { warn "TESTS 全部不在這顆頭,什麼都沒跑"; [ "$EXPECT" = green ] && exit 1; exit 0; }

# 1. 測試映像(形狀同 lin 的 90856-lin-tester:aib-lin-base + jq + tester uid 1000)
BASE=${BASE:-rust:trixie}   # 3e53b L1:第一輪 record 印出 digest 後,接線寫死 BASE=rust:trixie@sha256:<digest>
case $BASE in *@sha256:*) ;; *) say "BASE-UNPINNED $BASE(第一輪用;下面印 digest,之後寫死)";; esac
# r4:先明著 pull,digest 才會落在本機映像庫(buildkit 只把基底放進建置快取,r3 那輪 BASE-DIGEST 印成空白)
docker pull -q "$BASE" >/dev/null || die "docker pull $BASE 失敗"
grp "build image $IMG ($BASE + $TC)"
docker build -t "$IMG" --build-arg "BASE=$BASE" --build-arg "TC=$TC" - <<'DOCKERFILE'
ARG BASE
FROM ${BASE}
ARG TC
RUN apt-get update && apt-get install -y --no-install-recommends lld jq procps python3 \
 && rm -rf /var/lib/apt/lists/* \
 && rustup toolchain install "$TC" --profile minimal --component rustfmt --component clippy \
 && rustup default "$TC" \
 && groupadd -g 1000 tester && useradd -m -u 1000 -g 1000 -s /bin/bash tester
DOCKERFILE
rc=$?; endgrp; [ $rc -eq 0 ] || die "docker build rc=$rc"
dg=$(docker image inspect "$BASE" --format '{{join .RepoDigests " "}}' 2>/dev/null); say "BASE-DIGEST ${dg:-unknown}"
say "APT $(docker run --rm "$IMG" dpkg-query -W -f '${Package}=${Version} ' lld jq procps python3 2>/dev/null)"

# 3e53b M1:只放寬容器要寫的 target / CARGO_HOME;src 唯讀掛載、不 chmod(.git 不放寬)
chmod -R a+rwX "$OUTDIR/t" "$OUTDIR/ch" || die "chmod 失敗"

# RUN <mode> <name> <cmd>:mode=init 加 --init;name=fetch 以外 --network none;src 唯讀
RUN() {
  local mode=$1 n=$2 init="" net="--network none"; shift 2
  [ "$mode" = init ] && init="--init"
  [ "$n" = fetch ] && net=""   # 3e53b N1:只有 fetch 連網,編譯與測試都斷網
  docker run --rm $init $net --name "$TAG-$n" --user tester \
    -v "$SRC":/src:ro -v "$OUTDIR/t":/t -v "$OUTDIR/ch":/ch -w /src \
    -e CARGO_TARGET_DIR=/t -e CARGO_HOME=/ch -e CARGO_INCREMENTAL=0 \
    -e CARGO_PROFILE_DEV_DEBUG=0 -e CARGO_PROFILE_TEST_DEBUG=0 \
    -e "RUSTFLAGS=-D warnings -Clink-arg=-fuse-ld=lld" -e RUSTUP_HOME=/usr/local/rustup \
    "$IMG" bash -c "export PATH=/usr/local/cargo/bin:\$PATH; $*"
}
TARGS=""; for t in $PRESENT; do TARGS="$TARGS --test $t"; done
# r5 RUNH <name> <cmd>:host 情境 = 直接在 runner 上(非容器;runner 使用者;target 另放 th,不和容器的 uid 1000 檔混)
#   host 沒有 --network none(runner 本身要網路);編譯一樣 -D warnings,不用 lld(runner 不一定有)
RUNH() {
  shift 2   # <mode> <name>,與 RUN 同參數形狀
  ( cd "$SRC" && env CARGO_TARGET_DIR="$OUTDIR/th" CARGO_INCREMENTAL=0 CARGO_PROFILE_DEV_DEBUG=0 CARGO_PROFILE_TEST_DEBUG=0 \
      RUSTFLAGS="-D warnings" bash -c "$*" )
}
case " $MODES " in *" host "*) HOST=1 ;; *) HOST=0 ;; esac

# 2. 依賴 + 一次編好(之後每次只跑,不重編)
grp "cargo fetch"
RUN ctr fetch "cargo fetch --locked" > "$OUTDIR/logs/fetch.log" 2>&1; rc=$?
tail -5 "$OUTDIR/logs/fetch.log"; endgrp; [ $rc -eq 0 ] || { cat "$OUTDIR/logs/fetch.log"; die "fetch rc=$rc"; }
grp "build aibd tests:$TARGS (-D warnings)"
s=$SECONDS
RUN ctr build "cargo test --offline --locked -p aibd $TARGS --no-run" > "$OUTDIR/logs/build.log" 2>&1; rc=$?
tail -15 "$OUTDIR/logs/build.log"; endgrp
say "BUILD rc=$rc secs=$((SECONDS-s)) target=$(du -sh "$OUTDIR/t" | cut -f1) free=$(freegb "$OUTDIR")GB"
[ $rc -eq 0 ] || { cat "$OUTDIR/logs/build.log"; die "build rc=$rc(編不過不是容器情境的結論)"; }
if [ $HOST -eq 1 ]; then
  grp "build aibd tests on the runner host:$TARGS (-D warnings)"
  s=$SECONDS
  RUNH host build-host "cargo test --locked -p aibd $TARGS --no-run" > "$OUTDIR/logs/build-host.log" 2>&1; rc=$?
  tail -15 "$OUTDIR/logs/build-host.log"; endgrp
  say "BUILD-HOST rc=$rc secs=$((SECONDS-s)) target=$(du -sh "$OUTDIR/th" 2>/dev/null | cut -f1) free=$(freegb "$OUTDIR")GB"
  [ $rc -eq 0 ] || { cat "$OUTDIR/logs/build-host.log"; die "host build rc=$rc"; }
fi

# 3. 每情境 × 每次 × 每支
RED=0; RED_CTR=0
SUMMARY="$OUTDIR/summary.txt"   # 前面可能已寫了 WARNING 行,這裡接著寫
for mode in $MODES; do
  for i in $(seq 1 "$RUNS"); do
    for t in $PRESENT; do
      n="$mode-$i-$t"; L="$OUTDIR/logs/$n.log"; s=$SECONDS
      C="echo \"ENV pid1=\$(cat /proc/1/comm) uid=\$(id -u) nproc=\$(nproc) free=\$(df -Pk \$CARGO_TARGET_DIR | awk 'NR==2{printf \"%dGB\", \$4/1048576}')\"; cargo test --offline --locked -p aibd --test $t --no-fail-fast -- --nocapture"
      if [ "$mode" = host ]; then RUNH host "$n" "$C" > "$L" 2>&1; else RUN "$mode" "$n" "$C" > "$L" 2>&1; fi
      rc=$?
      envl=$(grep -m1 '^ENV ' "$L" || echo "ENV ?")
      sum=$(grep -E '^test result:' "$L" | awk '{p+=$4; f+=$6; i+=$8} END{printf "passed=%d failed=%d ignored=%d", p, f, i}')
      fails=$(grep -E '^test .* FAILED$' "$L" | awk '{print $2}' | tr '\n' ' ')
      line="RESULT mode=$mode run=$i test=$t rc=$rc secs=$((SECONDS-s)) $sum ${envl#ENV } failed_names=[${fails% }]"
      echo "$line" | tee -a "$SUMMARY"
      classify "$mode" "$L" "$rc"
      if [ $rc -ne 0 ] && [ $UNK -eq 0 ]; then
        grp "KNOWN-ONLY $n 原文(只有已知紅:${KNOWN_NAMES# })"; cat "$L"; endgrp
      elif [ $rc -ne 0 ]; then
        RED=$((RED+1)); [ "$mode" = ctr ] && RED_CTR=$((RED_CTR+1))
        grp "RED $n 原文(reason / diag / panicked)"; cat "$L"; endgrp
      else
        grep -E '^diag|reason' "$L" | head -20 | sed 's/^/    /' || true
      fi
    done
  done
done

# 3b. r5 刀檔:在 ctr 情境複製一份可寫的樹(不含 .git)跑;src 掛載仍唯讀。ctr 的基準測試有紅 ⇒ 不跑、不計咬
KRED=0; BRED=0
for kf in $KNIVES; do
  kn=$(basename "$kf" .sh)
  if [ ! -f "$SRC/$kf" ]; then warn "SKIP-ABSENT knife $kf(這顆頭沒有)"; continue; fi
  if [ "$RED_CTR" -gt 0 ]; then warn "SKIP knife $kf:ctr 情境基準測試有 $RED_CTR 次紅,刀不跑、不計咬"; continue; fi
  # r6 L1:刀檔自己用到的目標(--lib、--test X)先跑一次未變種的基準;紅 ⇒ 這檔不跑、不計咬
  KT=$(grep -oE -- '--(lib|test [A-Za-z0-9_]+)' "$SRC/$kf" | sort -u | tr '\n' ' ')
  if [ -n "$KT" ]; then
    LB="$OUTDIR/logs/kb-$kn.log"; s=$SECONDS
    RUN ctr "kb-$kn" "cargo test --offline --locked -p aibd $KT --no-fail-fast" > "$LB" 2>&1; rc=$?
    echo "KNIFE-BASELINE $kf targets=[${KT% }] rc=$rc secs=$((SECONDS-s)) $(grep -E '^test result:' "$LB" | awk '{p+=$4; f+=$6} END{printf "passed=%d failed=%d", p, f}')" | tee -a "$SUMMARY"
    classify ctr "$LB" "$rc"; KB_KNOWN=$KNOWN_NAMES
    if [ $rc -ne 0 ] && [ $UNK -gt 0 ]; then KRED=$((KRED+1)); BRED=$((BRED+1)); err "SKIP knife $kf:基準紅(rc=$rc,名單外 $UNK 支),刀不跑、不計咬"; grp "KNIFE-BASELINE-RED $kf"; grep -E '^test .* FAILED$|panicked|reason' "$LB" | head -40; endgrp; continue; fi
    [ $rc -ne 0 ] && say "KNIFE-BASELINE $kf 只有已知紅(${KB_KNOWN# }),刀照跑;咬在這幾支的刀判無效"
  else
    KB_KNOWN=""
  fi
  L="$OUTDIR/logs/k-$kn.log"; s=$SECONDS
  RUN ctr "k-$kn" "rm -rf /t/ksrc && mkdir -p /t/ksrc && tar -C /src --exclude=./.git -cf - . | tar -C /t/ksrc -xf - && cd /t/ksrc && export CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=/t/kt && bash $kf; r=\$?; rm -rf /t/ksrc; exit \$r" > "$L" 2>&1
  rc=$?
  b=$(grep -cE '^KNIFE .*: BITES' "$L"); m=$(grep -cE '^KNIFE .*: MISSES' "$L"); x=$(grep -cE '^KNIFE .*nothing changed' "$L")
  echo "KNIFE-FILE $kf rc=$rc secs=$((SECONDS-s)) BITES=$b MISSES=$m INVALID=$x" | tee -a "$SUMMARY"
  grep -E '^KNIFE ' "$L" | sed 's/^/    /' | tee -a "$SUMMARY"
  if [ $rc -ne 0 ] || [ "$m" -gt 0 ] || [ "$x" -gt 0 ] || [ "$b" -eq 0 ]; then
    KRED=$((KRED+1)); grp "KNIFE-RED $kf 原文末段"; tail -60 "$L"; endgrp
  fi
  # r8:咬在基準已知紅那支的刀不算咬(沒變種它也紅)
  for k in $KB_KNOWN; do
    if grep -E '^KNIFE .*: BITES' "$L" | grep -qF "'$k'"; then KRED=$((KRED+1)); err "KNIFE-VOID $kf:有刀咬在 $k,但它在基準就是已知紅,這把不算咬"; fi
  done
done

# r9(ebab8 12:53):每次都綠且 ≥3 次 ⇒ KNOWN-GREEN-ALL(err、計數);有紅有綠 ⇒ KNOWN-FLAKY(warning);全綠 <3 次 ⇒ notice
known_green_verdict() {
  local k pat src g rr n
  [ -n "$KNOWN_RED_ctr" ] || return 0
  while IFS='|' read -r k pat src; do
    [ -n "$k" ] || continue
    g=${KN_OK[$k]:-0}; rr=${KN_RED[$k]:-0}; n=$((g+rr))
    if [ "$g" -gt 0 ] && [ "$rr" -eq 0 ] && [ "$n" -ge 3 ]; then KNOWN_GREEN=$((KNOWN_GREEN+1)); err "KNOWN-GREEN-ALL $k 這個 job 的 ctr $n 次全綠:從 KNOWN_RED_ctr 拿掉(原記:$src)"
    elif [ "$g" -gt 0 ] && [ "$rr" -eq 0 ]; then notice "KNOWN-GREEN $k 這個 job 的 ctr $n 次全綠(<3 次,不判)"
    elif [ "$g" -gt 0 ]; then warn "KNOWN-FLAKY $k 紅 $rr/$n(可能紅,留在名單;不計 OK / RED)"; fi
  done <<< "$KNOWN_RED_ctr"
}
known_green_verdict

# 4. 總結(job 紀錄最後一段;08de5 的 yml 可把 summary.txt 貼進 GITHUB_STEP_SUMMARY)
# r8:第一行一眼看結論(3e53b:BASELINE-RED 放摘要第一行)
# r9(f163c / ebab8 11:10):四項全 0 才 OK;否則 RED 並列出非 0 的項
nz=""
[ $RED -gt 0 ] && nz="$nz runs=$RED"
[ $BRED -gt 0 ] && nz="$nz baseline_files=$BRED"
[ $KRED -gt 0 ] && nz="$nz knife_files=$KRED"
[ $KNOWN_GREEN -gt 0 ] && nz="$nz known_green=$KNOWN_GREEN"
if [ -z "$nz" ]; then st="OK"; else st="RED$nz"; fi
{ echo "$st | RED_runs=$RED BASELINE_RED_files=$BRED KNIFE_RED_files=$KRED KNOWN=$KNOWN_TOTAL KNOWN_GREEN=$KNOWN_GREEN expect=$EXPECT head=$HEAD"; cat "$SUMMARY"; } > "$SUMMARY.new" && mv "$SUMMARY.new" "$SUMMARY"
grp "SUMMARY head=$HEAD"
cat "$SUMMARY"
[ -n "$ABSENT" ] && echo "SKIP-ABSENT:$ABSENT"
echo "RED runs=$RED knife_red_files=$KRED expect=$EXPECT free_end=$(freegb "$OUTDIR")GB"
endgrp
[ $RED -gt 0 ] && warn "RED runs=$RED(record 模式不讓格紅;紅的原文在上面 RED 群組)"
[ $KRED -gt 0 ] && err "KNIFE-RED files=$KRED(刀沒全咬或刀檔停了;原文在 KNIFE-RED 群組)"
if [ "$EXPECT" = green ] && { [ $RED -gt 0 ] || [ -n "$ABSENT" ] || [ $KRED -gt 0 ] || [ $KNOWN_GREEN -gt 0 ]; }; then exit 1; fi
exit 0
