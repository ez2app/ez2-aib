#!/bin/bash
# 90856 12-03:「rust (Linux) ctr」格的容器情境(.github/workflows/linux-ctr.yml 呼叫;PR #917)
# 審查:3e53b r2 可 0/0/0/0(REVIEW-linux-ctr-scenario-90856-3e53b-1203);r3 依 f163c REVIEW-pr917-linux-ctr-f163c-1203
#   L1(缺檔 / 紅寫 ::warning:: 與 summary.txt,早退前也寫)、L2(TESTS 可覆寫、預設加 seat_send_redeliver_dgrs)、N1(檔頭更新)。
# r4(run 47137886086 紅):工具鏈要裝 rust-toolchain.toml 列的 rustfmt / clippy(不然非 root 開跑時 rustup 要補裝、寫不進 /usr/local/rustup);
#   先 docker pull 基底,BASE-DIGEST 才印得出來。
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
#             EXPECT=record(預設:只記錄、rc 0)| green(任一次紅或測試檔缺 ⇒ rc 1,#910 + 信橋進主線後用)
# 退出碼:0 = 跑完(record)或全綠(green);1 = EXPECT=green 而有紅 / 缺檔;2 = 前置失敗(docker、磁碟、映像、編譯)。
set -u -o pipefail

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
: > "$OUTDIR/summary.txt"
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
RUN apt-get update && apt-get install -y --no-install-recommends lld jq procps \
 && rm -rf /var/lib/apt/lists/* \
 && rustup toolchain install "$TC" --profile minimal --component rustfmt --component clippy \
 && rustup default "$TC" \
 && groupadd -g 1000 tester && useradd -m -u 1000 -g 1000 -s /bin/bash tester
DOCKERFILE
rc=$?; endgrp; [ $rc -eq 0 ] || die "docker build rc=$rc"
dg=$(docker image inspect "$BASE" --format '{{join .RepoDigests " "}}' 2>/dev/null); say "BASE-DIGEST ${dg:-unknown}"
say "APT $(docker run --rm "$IMG" dpkg-query -W -f '${Package}=${Version} ' lld jq procps 2>/dev/null)"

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

# 3. 每情境 × 每次 × 每支
RED=0
SUMMARY="$OUTDIR/summary.txt"   # 前面可能已寫了 WARNING 行,這裡接著寫
for mode in $MODES; do
  for i in $(seq 1 "$RUNS"); do
    for t in $PRESENT; do
      n="$mode-$i-$t"; L="$OUTDIR/logs/$n.log"; s=$SECONDS
      RUN "$mode" "$n" "echo \"ENV pid1=\$(cat /proc/1/comm) uid=\$(id -u) nproc=\$(nproc) free=\$(df -Pk /t | awk 'NR==2{printf \"%dGB\", \$4/1048576}')\"; cargo test --offline --locked -p aibd --test $t --no-fail-fast -- --nocapture" > "$L" 2>&1
      rc=$?
      envl=$(grep -m1 '^ENV ' "$L" || echo "ENV ?")
      sum=$(grep -E '^test result:' "$L" | awk '{p+=$4; f+=$6; i+=$8} END{printf "passed=%d failed=%d ignored=%d", p, f, i}')
      fails=$(grep -E '^test .* FAILED$' "$L" | awk '{print $2}' | tr '\n' ' ')
      line="RESULT mode=$mode run=$i test=$t rc=$rc secs=$((SECONDS-s)) $sum ${envl#ENV } failed_names=[${fails% }]"
      echo "$line" | tee -a "$SUMMARY"
      if [ $rc -ne 0 ]; then
        RED=$((RED+1))
        grp "RED $n 原文(reason / diag / panicked)"; cat "$L"; endgrp
      else
        grep -E '^diag|reason' "$L" | head -20 | sed 's/^/    /' || true
      fi
    done
  done
done

# 4. 總結(job 紀錄最後一段;08de5 的 yml 可把 summary.txt 貼進 GITHUB_STEP_SUMMARY)
grp "SUMMARY head=$HEAD"
cat "$SUMMARY"
[ -n "$ABSENT" ] && echo "SKIP-ABSENT:$ABSENT"
echo "RED runs=$RED expect=$EXPECT free_end=$(freegb "$OUTDIR")GB"
endgrp
[ $RED -gt 0 ] && warn "RED runs=$RED(record 模式不讓格紅;紅的原文在上面 RED 群組)"
if [ "$EXPECT" = green ] && { [ $RED -gt 0 ] || [ -n "$ABSENT" ]; }; then exit 1; fi
exit 0
