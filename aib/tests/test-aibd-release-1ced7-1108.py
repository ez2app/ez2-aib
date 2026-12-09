#!/usr/bin/env python3
# -*- coding: utf-8 -*-
# SPDX-License-Identifier: Apache-2.0
"""11-08 PLAN-rust-preview-today C1/C2:aibd-release.yml(Rust 預覽版發版)+ 安裝說明。

R1 只由 tag aibd-v* 發版;PR 只在改這支 / docs/aibd 時跑 build + smoke(自己當探針),沒有 pull_request_target
R2 權限:頂層 contents: read;只有 draft / verify / publish 有 contents: write;每個 checkout persist-credentials: false;不碰 PyPI / release.yml
R3 兩目標(macOS Apple Silicon、Windows x64;Intel 先不發)原生 build + smoke(--locked、release、-p aibd;
   --version 精確等於「aibd <版號> <os>-<arch>」、selfcheck rc 0,用 if 判,不靠 -e 中止;uname -m 要是該格的 CPU)
R4 draft / verify / publish 只在 meta 說 publish=true;draft 拒絕碰已存在的 release、建 draft + pre-release + 不當 latest、發版說明檔不在就停
R5 跑 meta 那段 bash(假 Cargo.toml):tag 版號對得上 + X.Y.Z 或 X.Y.Z-preview.N ⇒ publish=true(X.Y.Z ⇒ stable=true,2.0.0 起);對不上 / 其他 pre-release 寫法 ⇒ rc 1;
   不是 tag ⇒ publish=false
R6 verify 從 draft 下載、對 SHA256SUMS、再跑一次(--version 精確、uname -m);權杖只給下載那步,執行那步沒有
R7 先 draft → verify 全綠 → 才 publish(PATCH draft=false、make_latest=false)並用 API 讀回 draft=false prerelease=true、不是 latest
R8 draft 一律用 release id + API 找(建立後依 tag_name + draft 濾出恰一筆 id 傳下去;verify 用 asset API 下載、publish 用 id PATCH / 讀回),
   不靠 gh 用 tag 找 draft 的後備查找(a63ab 11-08 22:00:那條路沒實測)
   (11-08 三家深審 SUMMARY-deep-launch 第 1 點:verify 紅永不公開)
R9 build 與 verify 都跑 API 冒煙(scripts/aibd-api-smoke.py)與 sessions 冒煙(scripts/aibd-sessions-smoke.py,11-09 起 --require(定案 #19);
   verify 的冒煙在沒權杖的執行步、用 checkout 拿腳本,執行檔仍來自 draft)(a63ab 11-09 PLAN-preview2)
R10 draft 步驟實跑(假 gh / 假 sleep,11-09 run 42573353508:create 後列表 0.6 秒還是空的 ⇒ 整步紅):
   列表先空兩次再出現 ⇒ 重試後 rc 0、傳出 id;一直空 ⇒ 6 次後 rc 1、不傳 id;兩筆 ⇒ 不重試、rc 1;
   列表讀失敗 ⇒ 不重試、rc ≠ 0;用 id 讀回 draft=false / 附檔數不對 ⇒ rc 1。刀(改抽出的步驟文字):
   K1 拿掉重試 ⇒ 先空後有那格紅;K2 拿掉讀回比對 ⇒ draft=false 那格紅;K3 多筆也重試 ⇒ 兩筆那格紅(多睡)
D1 安裝說明(英 / 繁中):先對 SHA256SUMS 才執行、寫明沒簽章、標草稿(對客字要 Andy 看)
D2 macOS 指令實跑(假 curl、暫存 HOME):sha 對 ⇒ 裝好、跑兩次;sha 不符 / SHA256SUMS 沒這行 / 下載失敗 / 下載失敗但留著上次的舊檔 ⇒ 沒裝、沒執行
   (bb7dc 11-08 High:舊稿分行寫,sha 失敗仍 chmod / mv / 執行)
D4 三份 macOS 區塊沒有 `#` 註解:macOS Terminal 是互動式 zsh,interactivecomments 預設關 ⇒ `V=… # 註解` 會把 V 變空(11-08 1ced7 實測)
D5 實跑:互動式 zsh(-f,明確 unsetopt interactivecomments)貼上三份 macOS 區塊的設定行 ⇒ V / F 不得為空、不准 command not found(a63ab 11-08 23:20)
D3 Windows 指令順序:ErrorActionPreference Stop 在最前;找不到行 ⇒ 刪檔停;比對過才 Unblock-File / 執行
"""
import hashlib
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
WF = ROOT / ".github" / "workflows"
T = (WF / "aibd-release.yml").read_text(encoding="utf-8")


def job(name):
    m = re.search(r"(?ms)^  %s:\n(.*?)(?=^  [a-z][\w-]*:\n|\Z)" % re.escape(name), T)
    return m.group(1)


def step_script(job_name, step_id):
    blk = job(job_name)
    i = blk.index("id: %s" % step_id)
    lines = blk[i:].splitlines()
    k = next(n for n, ln in enumerate(lines) if ln.strip() == "run: |")
    ind = len(lines[k + 1]) - len(lines[k + 1].lstrip())
    out = []
    for ln in lines[k + 1:]:
        if ln.strip() and len(ln) - len(ln.lstrip()) < ind:
            break
        out.append(ln[ind:])
    return "\n".join(out) + "\n"


class Static(unittest.TestCase):
    def test_r1_triggers(self):
        self.assertRegex(T, r'(?m)^    tags: \["aibd-v\*"\]$')
        self.assertNotIn("pull_request_target", T)
        self.assertNotIn("workflow_dispatch", T, "只認 tag,不准手按發版")
        self.assertIn('- ".github/workflows/aibd-release.yml"', T)

    def test_r2_permissions_and_scope(self):
        head = T[:T.index("\njobs:")]
        self.assertRegex(head, r"(?m)^permissions:\n  contents: read$")
        writes = [n for n in ("meta", "build", "draft", "verify", "publish") if "contents: write" in job(n)]
        self.assertEqual(writes, ["draft", "verify", "publish"])
        cos = re.findall(r"uses: actions/checkout@v4\n(?:\s+with:\n(?:\s{10}.*\n)*)?", T)
        self.assertGreaterEqual(len(cos), 3)
        for c in cos:
            self.assertIn("persist-credentials: false", c)
        for bad in ("pypi", "twine", "self-hosted"):
            self.assertNotIn(bad, T.replace("aibd-release.yml", ""), bad)
        self.assertNotIn("aibd-release", (WF / "release.yml").read_text(encoding="utf-8"))

    def test_r3_build_and_smoke(self):
        b = job("build")
        targets = re.findall(r"(?m)^          - target: (\S+)$", b)
        self.assertEqual(targets, ["aarch64-apple-darwin", "x86_64-pc-windows-msvc"],
                         "11-08 a63ab:macOS Intel 沒有機器能驗 ⇒ 不發(之後 lipo universal 補)")
        self.assertNotIn("macos-15-intel", T)
        self.assertIn('EXPECTED_FILES: "%d"' % len(targets), job("draft"), "draft 檢查的檔數要跟矩陣一致")
        vt = re.findall(r"target: ([\w-]+), exe", job("verify"))
        self.assertEqual(vt, targets, "verify 矩陣要跟 build 一致")
        self.assertIn('cargo build --release --locked -p aibd -p aib-fixture-tree --target "$TARGET"', b)
        self.assertEqual(re.findall(r"(?m)^            plat: (\S+)", b), ["macos-aarch64", "windows-x86_64"])
        self.assertEqual(re.findall(r"(?m)^            arch: (\S+)", b), ["arm64", "x86_64"])
        self.assertIn('[ "$out" = "aibd $VERSION $PLAT" ]', b)
        self.assertNotIn('*"$VERSION"*', T, "--version 不准用子字串比對")
        self.assertIn('[ "$m" = "$ARCH" ]', b)
        self.assertRegex(b, r'if "\$bin" selfcheck; then')
        self.assertIn("if-no-files-found: error", b)

    def test_r4_publish_guards(self):
        for n in ("draft", "verify", "publish"):
            self.assertIn("if: needs.meta.outputs.publish == 'true'", job(n))
        d = job("draft")
        self.assertIn("already exist", d)
        self.assertIn('gh release create "$TAG" --draft "${kind[@]}" --latest=false --verify-tag', d)
        self.assertIn('if [ "$STABLE" = true ]; then kind=(); title="aibd $VERSION"', d)
        self.assertIn('else kind=(--prerelease); title="aibd $VERSION (preview)"; fi', d)
        self.assertIn("STABLE: ${{ needs.meta.outputs.stable }}", d)
        self.assertIn("RELEASE-NOTES-${VERSION}.md", d)
        self.assertIn('[ "$n" -eq "$EXPECTED_FILES" ]', d)

    def test_r6_verify_downloads_and_checks(self):
        v = job("verify")
        self.assertIn("needs: [meta, draft]", v)
        self.assertIn("-c mine.sha", v)
        self.assertRegex(v, r'if "\./\$NAME" selfcheck; then')
        self.assertIn('[ "$out" = "aibd $VERSION $PLAT" ]', v)
        self.assertIn('[ "$m" = "$ARCH" ]', v)
        dl, run = v.split("- name: run what was uploaded")
        self.assertIn("GH_TOKEN", dl)
        self.assertNotIn("GH_TOKEN", run, "跑剛下載的執行檔時不給它權杖")
        self.assertNotIn("GH_TOKEN", v[:v.index("steps:")], "權杖不放 job 層 env")
        vt = re.findall(r"target: ([\w-]+), exe: \S+, plat: ([\w-]+), arch: (\w+)", v)
        self.assertEqual(vt, [("aarch64-apple-darwin", "macos-aarch64", "arm64"),
                              ("x86_64-pc-windows-msvc", "windows-x86_64", "x86_64")])

    def test_r7_draft_then_verify_then_publish(self):
        p = job("publish")
        # 2.0.0 (Andy 12-09): X.Y.Z ⇒ a release and the latest; X.Y.Z-preview.N ⇒ a pre-release, never latest
        self.assertIn("STABLE: ${{ needs.meta.outputs.stable }}", p)
        self.assertIn('if [ "$STABLE" = true ]; then pre=false; latest=true; else pre=true; latest=false; fi', p)
        self.assertIn('-X PATCH "repos/$GH_REPO/releases/$RID" -F draft=false -F prerelease=$pre -f make_latest=$latest', p)
        self.assertIn('[ "$got" = "draft=false prerelease=$pre tag=$TAG" ]', p)
        self.assertIn('[ "$latest" = "$TAG" ] || { echo "::error::$TAG is a release but', p)
        self.assertIn('[ "$latest" != "$TAG" ] || { echo "::error::$TAG became the repo\'s latest release"', p)
        self.assertIn('releases/latest', p)
        self.assertNotIn('|| true', p, "讀不到 latest 不准當成確認")
        self.assertIn('*"HTTP 404"*) latest=""', p)
        self.assertNotIn("gh release create", p)
        self.assertNotIn("PATCH", job("draft") + job("verify"))
        self.assertIn("needs: [meta, draft, verify]", p, "verify 全綠才公開")
        order = [T.index("\n  %s:\n" % n) for n in ("meta", "build", "draft", "verify", "publish")]
        self.assertEqual(order, sorted(order))


    def test_r8_draft_found_by_release_id_not_by_tag(self):
        for bad in ("gh release view", "gh release download", "gh release edit", "releases/tags/"):
            self.assertNotIn(bad, T, "draft 不准靠 tag 查找:%s" % bad)
        d = job("draft")
        self.assertIn("release_id: ${{ steps.mk.outputs.release_id }}", d)
        self.assertIn('echo "release_id=$ids" >> "$GITHUB_OUTPUT"', d)
        self.assertIn("rel_ids true", d)
        self.assertIn("expected exactly one draft", d)
        for n in ("verify", "publish"):
            self.assertIn("RID: ${{ needs.draft.outputs.release_id }}", job(n))
            self.assertIn('[ -n "$RID" ]', job(n))
        v = job("verify")
        self.assertIn('repos/$GH_REPO/releases/$RID/assets', v)
        self.assertIn('-H "Accept: application/octet-stream" "repos/$GH_REPO/releases/assets/$aid"', v)


    def test_r9_api_and_sessions_smoke_in_build_and_verify(self):
        b, v = job("build"), job("verify")
        self.assertIn('-I scripts/aibd-api-smoke.py "dist/${NAME}"', b)
        self.assertIn('-I scripts/aibd-sessions-smoke.py --require --fixture "target/${TARGET}/release/aib-fixture-tree${EXE}" "dist/${NAME}"', b)  # 定案 #19:API 合了 ⇒ 必過;#593 起用原生 fixture(M1 閘拒直譯器)
        self.assertLess(b.index("selfcheck rc 0"), b.index("aibd-api-smoke.py"))
        self.assertLess(b.index("aibd-sessions-smoke.py"), b.index("upload-artifact"), "冒煙沒過不准上傳")
        dl, run = v.split("- name: run what was uploaded")
        self.assertIn('-I ../scripts/aibd-api-smoke.py "./$NAME"', run, "冒煙跑的是從 draft 下載的那份")
        self.assertIn('-I ../scripts/aibd-sessions-smoke.py --require --fixture "../fx/aib-fixture-tree${EXE}" "./$NAME"', run)  # 定案 #19;#593 fixture
        self.assertNotIn("GH_TOKEN", run)
        self.assertLess(v.index("uses: actions/checkout@v4"), v.index("gh api"), "checkout 會清工作區:要在下載之前")
        self.assertIn('- "scripts/aibd-*-smoke.py"', T, "改冒煙腳本的 PR 也要跑這支 workflow")
        for script in ("aibd-api-smoke.py", "aibd-sessions-smoke.py"):
            with self.subTest(script=script):
                self.assertTrue((ROOT / "scripts" / script).is_file(), "workflow 叫的腳本要在倉裡:%s" % script)

    def test_r11_aib_capture_built_signed_shipped_and_verified(self):
        # 2.0.0 (DECISION-v2-release 3): a Mac's 📸 needs aib-capture beside aibd, built for that aibd's CDHash
        b, d, v = job("build"), job("draft"), job("verify")
        sign = b.index('/usr/bin/codesign -s - -f --options runtime --identifier app.Ez2.AIB.aibd "dist/${NAME}"')
        cap = b.index('AIB_CAPTURE_TARGET="$TARGET" bash scripts/release/aib-capture-mac.sh "dist/${NAME}" "dist/${cname}"')
        self.assertLess(sign, cap, "aibd 先簽,aib-capture 才照它的 CDHash 建")
        self.assertLess(cap, b.index("- name: smoke (--version, selfcheck)"), "冒煙跑的是簽過的那份")
        self.assertIn("--entitlements", (ROOT / "scripts" / "release" / "aib-capture-mac.sh").read_text(encoding="utf-8"))
        self.assertNotIn("--entitlements", b, "aibd 不帶 entitlement(aib-signlint C1)")
        self.assertIn('chmod 555 "dist/${cname}"', b)
        self.assertIn('[ "$rc" = 5 ] || { echo "::error::${cname} select from a shell exited $rc, want 5"', b)
        self.assertIn("name: ${{ env.CAPTURE }}", b)
        self.assertIn('CAPTURE_FILES: "1"', d)
        self.assertIn("pattern: aib-capture-*", d)
        self.assertIn("sha256sum aibd-* aib-capture-* > SHA256SUMS", d)
        self.assertIn("dist/aibd-* dist/aib-capture-* dist/SHA256SUMS", d)
        self.assertEqual(d.count("CAPTURE_FILES + "), 2, "兩次讀回的附檔數都算進 aib-capture")
        self.assertIn('[ "$RUNNER_OS" = macOS ] && wants="$wants $CAPTURE"', v)
        self.assertIn('grep " ${CAPTURE}\\$" SHA256SUMS >> mine.sha', v)
        self.assertIn('[ "${#want}" = 40 ] && [ "$got" = "$want" ]', v, "下載的 aib-capture 是為下載的 aibd 建的")
        self.assertIn('/usr/bin/codesign -v --strict "$f"', v)
        self.assertIn('rc=0; "./$CAPTURE" select "$RUNNER_TEMP/never.png" || rc=$?', v, "下載回來的 aib-capture 從 shell 叫 select 要被拒(aeb5c L2)")
        self.assertIn('[ "$rc" = 5 ] || { echo "::error::$CAPTURE select from a shell exited $rc, want 5"', v)
        self.assertIn('[ -z "$ent" ] || { echo "::error::$f has entitlements: $ent"', v)
        self.assertIn('= app.Ez2.AIB.capture ] ||', v, "aib-capture 用自己的 Identifier 簽(afb95 L1)")

    def test_r12_cloud_host_x_y_z_is_a_release_but_never_latest(self):
        # 2.0.0: cloud-host X.Y.Z is not a pre-release; latest stays aibd's (only aibd-release sets it)
        c = (WF / "cloud-host.yml").read_text(encoding="utf-8")
        self.assertIn('case "$ver" in *-preview.*) echo "stable=false" >> "$GITHUB_OUTPUT" ;; *) echo "stable=true" >> "$GITHUB_OUTPUT" ;; esac', c)
        self.assertEqual(c.count("STABLE: ${{ needs.meta.outputs.stable }}"), 2, "draft 與 publish 兩段")
        self.assertIn('if [ "$STABLE" = true ]; then kind=(); else kind=(--prerelease); fi', c)
        self.assertIn('gh release create "$TAG" --draft "${kind[@]}" --latest=false', c)
        self.assertNotIn("--draft --prerelease", c)
        self.assertIn('-F draft=false -F prerelease=$pre -f make_latest=false', c)
        self.assertNotIn("make_latest=true", c)
        self.assertIn('[ "$got" = "draft=false prerelease=$pre tag=$TAG" ]', c)
        self.assertEqual(c.count('if [ "$STABLE" = true ]; then pre=false; else pre=true; fi'), 2, "寫與讀回用同一個判斷")


FAKE_GH = r"""#!/bin/bash
# 假 gh:列表第 N 次呼叫回 $FAKE/list.N(沒有就回 list.default;檔內容 = --jq 之後的 TSV,可放 'FAIL' 讓它 rc 1)
#   create 記一筆;用 id 讀單筆回 $FAKE/one。每次呼叫記到 $FAKE/calls。
echo "$*" >> "$FAKE/calls"
if [ "$1 $2" = "release create" ]; then touch "$FAKE/created"; exit 0; fi
case "$*" in
  *"--paginate repos/"*"/releases?per_page=100"*)
    n=$(( $(cat "$FAKE/n" 2>/dev/null || echo 0) + 1 )); echo $n > "$FAKE/n"
    f="$FAKE/list.$n"; [ -f "$f" ] || f="$FAKE/list.default"
    if [ "$(cat "$f")" = FAIL ]; then echo "HTTP 502" >&2; exit 1; fi
    cat "$f"; exit 0;;
  *"repos/"*"/releases/"*) cat "$FAKE/one"; exit 0;;
esac
echo "fake gh: unexpected $*" >&2; exit 9
"""


class DraftRun(unittest.TestCase):
    TAG = "aibd-v0.2.0-preview.9"
    LINE = "77\taibd-v0.2.0-preview.9\ttrue\n"

    def run_step(self, lists, one="draft=true tag=aibd-v0.2.0-preview.9 assets=3", script=None, capture=None):
        # capture: None = no aib-capture (CAPTURE_FILES 0); else (file bytes, build line or None, SHA256SUMS sha)
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            fake, work = d / "fake", d / "work"
            fake.mkdir()
            (work / "docs" / "aibd").mkdir(parents=True)
            (work / "docs" / "aibd" / "RELEASE-NOTES-0.2.0-preview.9.md").write_text("notes\n", encoding="utf-8")
            (fake / "gh").write_text(FAKE_GH, encoding="utf-8")
            (fake / "sleep").write_text('#!/bin/bash\necho "$1" >> "$FAKE/sleeps"\n', encoding="utf-8")
            for f in ("gh", "sleep"):
                (fake / f).chmod(0o755)
            (fake / "list.default").write_text("", encoding="utf-8")
            for n, body in lists.items():
                (fake / ("list.%s" % n)).write_text(body, encoding="utf-8")
            (fake / "one").write_text(one + "\n", encoding="utf-8")
            rt = d / "rt"
            rt.mkdir()
            (work / "dist").mkdir()
            (work / "capture-lines").mkdir()
            if capture:
                body, line, sha = capture
                c = "aib-capture-0.2.0-preview.9-aarch64-apple-darwin"
                (work / "dist" / c).write_bytes(body)
                (work / "dist" / "SHA256SUMS").write_text("%s  %s\n" % (sha, c), encoding="utf-8")
                if line is not None:
                    (work / "capture-lines" / (c + ".line")).write_text(line + "\n", encoding="utf-8")
            out = d / "out"
            env = dict(os.environ, FAKE=str(fake), PATH="%s:%s" % (fake, os.environ.get("PATH", "")), TAG=self.TAG,
                       VERSION="0.2.0-preview.9", GH_REPO="o/r", EXPECTED_FILES="2", GITHUB_OUTPUT=str(out),
                       RUNNER_TEMP=str(rt), CAPTURE_FILES="1" if capture else "0")
            r = subprocess.run(["bash", "--noprofile", "--norc", "-eo", "pipefail", "-c", script or step_script("draft", "mk")],
                               cwd=str(work), env=env, capture_output=True, text=True, timeout=60, stdin=subprocess.DEVNULL)
            sleeps = len((fake / "sleeps").read_text().split()) if (fake / "sleeps").exists() else 0
            got = out.read_text(encoding="utf-8") if out.exists() else ""
            self.notes = (rt / "notes.md").read_text(encoding="utf-8") if (rt / "notes.md").exists() else ""
            self.created = (fake / "created").exists()
        return r.returncode, got, sleeps, r.stdout + r.stderr

    def test_r11b_each_aib_capture_build_line_goes_into_the_notes(self):
        sha, cd = "a" * 64, "b" * 40
        line = "aib-capture %s for aibd %s" % (sha, cd)
        rc, got, _, log = self.run_step({2: self.LINE}, one="draft=true tag=aibd-v0.2.0-preview.9 assets=4",
                                        capture=(b"cap", line, sha))
        self.assertEqual(rc, 0, log)
        self.assertIn("release_id=77", got)
        self.assertTrue(self.notes.startswith("notes\n"), self.notes)
        self.assertIn(line + "  (aib-capture-0.2.0-preview.9-aarch64-apple-darwin)", self.notes)
        for case, cap in (("另一個 sha", (b"cap", "aib-capture %s for aibd %s" % ("c" * 64, cd), sha)),
                          ("沒有那一行", (b"cap", None, sha)),
                          ("不在 SHA256SUMS", (b"cap", line, ""))):
            with self.subTest(case=case):
                rc, got, _, log = self.run_step({2: self.LINE}, one="draft=true tag=aibd-v0.2.0-preview.9 assets=4",
                                                capture=cap)
                self.assertEqual(rc, 1, log)
                self.assertFalse(self.created, "%s: 草稿不准建\n%s" % (case, log))

    def test_r10a_listed_late_is_retried(self):
        rc, got, sleeps, log = self.run_step({2: "", 3: "", 4: self.LINE})   # 呼叫 1 = 建立前查舊的
        self.assertEqual(rc, 0, log)
        self.assertIn("release_id=77", got)
        self.assertEqual(sleeps, 2, log)
        self.assertIn("not listed yet (try 1/6", log)

    def test_r10b_never_listed_is_red_without_id(self):
        rc, got, sleeps, log = self.run_step({})
        self.assertEqual(rc, 1, log)
        self.assertIn("expected exactly one draft", log)
        self.assertNotIn("release_id", got)
        self.assertEqual(sleeps, 5, "6 次查、中間等 5 次")

    def test_r10c_two_drafts_stop_at_once(self):
        two = self.LINE + "78\taibd-v0.2.0-preview.9\ttrue\n"
        rc, got, sleeps, log = self.run_step({2: two})
        self.assertEqual((rc, sleeps), (1, 0), log)
        self.assertNotIn("release_id", got)

    def test_r10d_list_read_failure_is_not_retried_as_empty(self):
        rc, got, sleeps, log = self.run_step({2: "FAIL"})
        self.assertNotEqual(rc, 0, log)
        self.assertEqual(sleeps, 0, log)
        self.assertNotIn("release_id", got)

    def test_r10e_read_back_must_be_a_draft_with_all_files(self):
        for one in ("draft=false tag=aibd-v0.2.0-preview.9 assets=3", "draft=true tag=aibd-v0.2.0-preview.9 assets=2",
                    "draft=true tag=aibd-v0.2.0-preview.8 assets=3"):
            with self.subTest(one=one):
                rc, got, sleeps, log = self.run_step({2: self.LINE}, one=one)
                self.assertEqual(rc, 1, log)
                self.assertIn("reads back as", log)
                self.assertNotIn("release_id", got)

    def test_r10_knives_on_the_step_text(self):
        s = step_script("draft", "mk")
        k1 = re.sub(r"(?s)ids=\"\"\nfor try in .*?done\n", "ids=$(rel_ids true)\n", s)
        k2 = s.replace('[ "$got" = "$want" ] ||', 'true ||')
        k3 = s.replace('[ -n "$ids" ] && break', '[ "$(printf \'%s\\n\' "$ids" | grep -c .)" = 1 ] && break')
        for tag, ks in (("K1", k1), ("K2", k2), ("K3", k3)):
            self.assertNotEqual(ks, s, "%s 錨沒中,刀沒落" % tag)
        rc, _, _, _ = self.run_step({2: "", 3: self.LINE}, script=k1)
        self.assertEqual(rc, 1, "K1 拿掉重試應該在『先空後有』紅")
        rc, _, _, _ = self.run_step({2: self.LINE}, one="draft=false tag=aibd-v0.2.0-preview.9 assets=3", script=k2)
        self.assertEqual(rc, 0, "K2 拿掉讀回比對 ⇒ draft=false 會被放過(證明 R10e 咬得到)")
        rc, _, sleeps, _ = self.run_step({2: self.LINE + "78\taibd-v0.2.0-preview.9\ttrue\n"}, script=k3)
        self.assertEqual(sleeps, 5, "K3 多筆也重試 ⇒ 會多睡(R10c 斷言 sleeps 0 咬得到)")


@unittest.skipUnless(sys.version_info >= (3, 11), "meta uses tomllib (Python 3.11+, as on ubuntu-latest)")
class Meta(unittest.TestCase):
    def run_meta(self, version, ref_type, ref_name):
        with tempfile.TemporaryDirectory() as d:
            Path(d, "Cargo.toml").write_text('[workspace.package]\nversion = "%s"\n' % version, encoding="utf-8")
            out = Path(d, "out")
            env = dict(os.environ, REF_TYPE=ref_type, REF_NAME=ref_name, GITHUB_OUTPUT=str(out))
            r = subprocess.run(["bash", "-e", "-c", step_script("meta", "v")], cwd=d, env=env,
                               capture_output=True, text=True, timeout=30)
            got = out.read_text(encoding="utf-8") if out.exists() else ""
        return r.returncode, got, r.stdout + r.stderr

    def test_r5(self):
        rc, got, log = self.run_meta("0.2.0-preview.1", "tag", "aibd-v0.2.0-preview.1")
        self.assertEqual(rc, 0, log)
        self.assertIn("publish=true", got)
        self.assertIn("version=0.2.0-preview.1", got)
        self.assertIn("stable=false", got)
        rc, got, log = self.run_meta("0.2.0-preview.1", "tag", "aibd-v0.2.0-preview.2")
        self.assertEqual(rc, 1, log)
        self.assertNotIn("publish=true", got)
        rc, got, log = self.run_meta("2.0.0", "tag", "aibd-v2.0.0")
        self.assertEqual(rc, 0, log)
        self.assertIn("publish=true", got)
        self.assertIn("stable=true", got, "2.0.0 起正式版號發成 release")
        for bad in ("0.2.0-rc.1", "0.2.0-preview", "0.2.0-preview.1-x", "0.2-preview.1", "0.2.0-preview.a"):
            with self.subTest(bad=bad):
                rc, got, log = self.run_meta(bad, "tag", "aibd-v" + bad)
                self.assertEqual(rc, 1, "只收 X.Y.Z 或 X.Y.Z-preview.N:%s" % bad)
                self.assertNotIn("publish=true", got)
        rc, got, log = self.run_meta("1.12.30-preview.12", "tag", "aibd-v1.12.30-preview.12")
        self.assertEqual(rc, 0, log)
        rc, got, log = self.run_meta("0.2.0-preview.1", "branch", "feat/x")
        self.assertEqual(rc, 0, log)
        self.assertIn("publish=false", got)


class Docs(unittest.TestCase):
    def test_d1_install_notes(self):
        for f in ("INSTALL.md", "INSTALL.zh-TW.md"):
            with self.subTest(f=f):
                t = (ROOT / "docs" / "aibd" / f).read_text(encoding="utf-8")
                self.assertIn("SHA256SUMS", t)
                self.assertIn("shasum -a 256 -c", t)
                self.assertIn("Get-FileHash", t)
                self.assertTrue("DRAFT" in t or "草稿" in t, "對客字:Andy 看過才公開")
                self.assertTrue("not signed" in t or "沒有簽章" in t)
                i_check, i_run = t.index("shasum -a 256 -c"), t.index("--version")
                self.assertLess(i_check, i_run, "先對雜湊才執行")

    def test_d6_install_and_notes_follow_the_workspace_version(self):
        # aibd-release.yml drafts from docs/aibd/RELEASE-NOTES-${VERSION}.md and stops without it
        self.assertTrue((ROOT / "docs" / "aibd" / ("RELEASE-NOTES-%s.md" % CUR)).exists(), CUR)
        self.assertIn("RELEASE-NOTES-%s.md" % CUR, NOTES, "新版說明檔要加進 NOTES(和 docs_only.py DOC_EXCLUDE)")
        for f in ("INSTALL.md", "INSTALL.zh-TW.md", "RELEASE-NOTES-%s.md" % CUR):
            with self.subTest(f=f):
                sh = block(f, "sh")
                self.assertIn("\nV=%s\n" % CUR, "\n" + sh, "macOS 區塊 V= 要跟 Cargo.toml 一樣")
                if f in CMD_PASTED:
                    self.assertIn("\nset V=%s\n" % CUR, "\n" + block(f, "bat"), "Windows cmd 區塊 V 要跟 Cargo.toml 一樣")
                else:
                    self.assertIn('$V = "%s"' % CUR, block(f, "powershell"), "Windows 區塊 $V 要跟 Cargo.toml 一樣")



# INSTALL follows the workspace version; each release-notes file pins the version in its own name
CUR = re.search(r'^version = "(.+?)"', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M).group(1)
# 寫成字面檔名:test-docs-only 的守門才掃得到,docs_only.py 的 DOC_EXCLUDE 也要有同一行(不然只改說明檔的 PR
# 會被當純文件、跳過這支測試)。升版時在這裡加一行,d6 會提醒
NOTES_LITERAL = ("RELEASE-NOTES-0.2.0-preview.1.md", "RELEASE-NOTES-0.2.0-preview.2.md", "RELEASE-NOTES-0.2.0-preview.3.md", "RELEASE-NOTES-0.2.0-preview.4.md", "RELEASE-NOTES-0.2.0-preview.5.md", "RELEASE-NOTES-0.2.0-preview.6.md", "RELEASE-NOTES-0.2.0-preview.7.md")
# Andy 11-22「核准，並且根治」:preview.8 起的說明檔從資料夾讀,升版不必再改這支 Python;docs_only.py 用前綴
# DOC_EXCLUDE_PREFIXES 認它們。上面的字面清單留著(test-docs-only 的守門要看到 1–7 每一條還有人提到)。
NOTES = NOTES_LITERAL + tuple(sorted(
    p.name for p in (ROOT / "docs" / "aibd").glob("RELEASE-NOTES-*.md") if p.name not in NOTES_LITERAL))
PASTED = ("INSTALL.md", "INSTALL.zh-TW.md") + NOTES
# Andy 11-16 09:0x: Windows install in cmd, not PowerShell (preview.6 on); preview.1–5 keep PowerShell
PS_PASTED = NOTES_LITERAL[:5]
CMD_PASTED = tuple(f for f in NOTES if f not in PS_PASTED)


def ver_of(f):
    m = re.match(r"RELEASE-NOTES-(.+)\.md$", f)
    return m.group(1) if m else CUR


def name_of(f):
    return "aibd-%s-aarch64-apple-darwin" % ver_of(f)


def block(f, lang):
    t = (ROOT / "docs" / "aibd" / f).read_text(encoding="utf-8")
    return re.search(r"```%s\n(.*?)```" % lang, t, re.S).group(1)


FAKE_CURL = """#!/bin/sh
# fake curl: `curl -fLO URL...` copies basename(URL) from $SRC; missing file => rc 22 like curl -f
for a in "$@"; do case "$a" in -*) ;; *) n=${a##*/}; [ -f "$SRC/$n" ] || exit 22; cp "$SRC/$n" "./$n" ;; esac; done
"""


@unittest.skipUnless(shutil.which("shasum") and shutil.which("bash"), "needs shasum + bash")
class InstallRuns(unittest.TestCase):
    def run_block(self, f, sums, stale=False):
        NAME = name_of(f)
        with tempfile.TemporaryDirectory() as d:
            d = Path(d)
            home, src, fbin = d / "home", d / "src", d / "fbin"
            for p in (home / "Downloads", src, fbin):
                p.mkdir(parents=True)
            mark = d / "ran.log"
            if stale:      # last attempt left an old binary + old SHA256SUMS in ~/Downloads and an old install
                old = "#!/bin/sh\necho \"stale $*\" >> %s\n" % shlex.quote(str(mark))
                (home / "Downloads" / NAME).write_text(old, encoding="utf-8")
                (home / "Downloads" / "SHA256SUMS").write_text(
                    "%s  %s\n" % (hashlib.sha256(old.encode()).hexdigest(), NAME), encoding="utf-8")
                (home / ".local" / "bin").mkdir(parents=True)
                (home / ".local" / "bin" / "aibd").write_text("old install\n", encoding="utf-8")
            # 2.0.0: INSTALL (and every notes file whose Mac block fetches it) also places aib-capture beside
            # aibd, checked on its own SHA256SUMS line (9ad07 REVIEW-pr996 M1)
            cap = f in ("INSTALL.md", "INSTALL.zh-TW.md") or "aib-capture-" in block(f, "sh")
            CNAME = "aib-capture-%s-aarch64-apple-darwin" % ver_of(f)
            if cap:
                (src / CNAME).write_bytes(b"capture build")
            exe = src / NAME
            if sums != "no-binary":
                exe.write_text("#!/bin/sh\necho \"$*\" >> %s\n" % shlex.quote(str(mark)), encoding="utf-8")
            good = hashlib.sha256(exe.read_bytes()).hexdigest() if exe.exists() else "0" * 64
            lines = {"ok": "%s  %s\n" % (good, NAME), "no-binary": "%s  %s\n" % (good, NAME),
                     "cap-bad": "%s  %s\n" % (good, NAME), "cap-missing": "%s  %s\n" % (good, NAME),
                     "bad": "%s  %s\n" % ("f" * 64, NAME), "missing": "%s  aibd-other\n" % good}[sums]
            if cap and sums != "cap-missing":
                csum = "f" * 64 if sums == "cap-bad" else hashlib.sha256(b"capture build").hexdigest()
                lines += "%s  %s\n" % (csum, CNAME)
            (src / "SHA256SUMS").write_text(lines, encoding="utf-8")
            (fbin / "curl").write_text(FAKE_CURL, encoding="utf-8")
            (fbin / "curl").chmod(0o755)
            env = dict(os.environ, HOME=str(home), SRC=str(src), PATH="%s:%s" % (fbin, os.environ.get("PATH", "")))
            here = set(os.listdir("."))
            # run where a user pastes it (~/Downloads holds the stale files); never in the repo / test cwd
            r = subprocess.run(["bash", "-c", block(f, "sh")], env=env, cwd=str(home / "Downloads"),
                               capture_output=True, text=True, timeout=60)
            self.assertEqual(set(os.listdir(".")) - here, set(), "安裝段的下載檔不准落在測試的 cwd")
            inst = home / ".local" / "bin" / "aibd"
            installed = inst.exists() and inst.read_text(encoding="utf-8") != "old install\n"
            ran = mark.read_text(encoding="utf-8").split("\n")[:-1] if mark.exists() else []
            if cap:
                c = home / ".local" / "bin" / "aib-capture"
                self.last_capture = (c.read_bytes(), c.stat().st_mode & 0o7777) if c.exists() else None
            return r.returncode, installed, ran, r.stdout + r.stderr

    def test_d2_only_a_matching_checksum_installs_and_runs(self):
        for f in ("INSTALL.md", "INSTALL.zh-TW.md"):
            with self.subTest(f=f, case="ok"):
                rc, inst, ran, log = self.run_block(f, "ok")
                self.assertEqual((rc, inst, ran), (0, True, ["--version", "selfcheck"]), log)
                self.assertEqual(self.last_capture, (b"capture build", 0o555), "aib-capture 要放在 aibd 旁、555\n" + log)
            for case in ("cap-bad", "cap-missing"):
                with self.subTest(f=f, case=case):
                    rc, inst, ran, log = self.run_block(f, case)
                    self.assertNotEqual(rc, 0, log)
                    self.assertFalse(inst, "%s: aib-capture 沒核過，aibd 也不准裝\n%s" % (case, log))
                    self.assertEqual(ran, [], log)
                    self.assertIsNone(self.last_capture, "%s: aib-capture 沒核過不准放\n%s" % (case, log))
            for case in ("bad", "missing", "no-binary"):
                with self.subTest(f=f, case=case):
                    rc, inst, ran, log = self.run_block(f, case)
                    self.assertNotEqual(rc, 0, log)
                    self.assertFalse(inst, "%s: 不准裝\n%s" % (case, log))
                    self.assertEqual(ran, [], "%s: 不准執行\n%s" % (case, log))
            with self.subTest(f=f, case="stale old files, download fails"):
                rc, inst, ran, log = self.run_block(f, "no-binary", stale=True)
                self.assertNotEqual(rc, 0, log)
                self.assertFalse(inst, "舊檔不准被搬去裝\n" + log)
                self.assertEqual(ran, [], "舊檔不准被執行\n" + log)

    def test_d2_release_notes_block_too(self):
        for f in NOTES:
            with self.subTest(f=f, case="ok"):
                rc, inst, ran, log = self.run_block(f, "ok")
                self.assertEqual((rc, inst, ran), (0, True, ["--version", "selfcheck"]), log)
            if "aib-capture-" in block(f, "sh"):
                for case in ("cap-bad", "cap-missing"):
                    with self.subTest(f=f, case=case):
                        rc, inst, ran, log = self.run_block(f, case)
                        self.assertNotEqual(rc, 0, log)
                        self.assertFalse(inst, log)
                        self.assertEqual(ran, [], log)
                        self.assertIsNone(self.last_capture, log)
            with self.subTest(f=f, case="bad"):
                rc, inst, ran, log = self.run_block(f, "bad")
                self.assertNotEqual(rc, 0, log)
                self.assertFalse(inst, log)
                self.assertEqual(ran, [], log)



class InstallZshPaste(unittest.TestCase):
    def test_d4_no_comments_in_sh_blocks(self):
        for f in PASTED:
            with self.subTest(f=f):
                for n, ln in enumerate(block(f, "sh").splitlines(), 1):
                    code = re.sub(r'"[^"]*"', '""', ln)       # 引號裡的 # 不算(例:網址片段)
                    self.assertNotIn("#", code, "%s 第 %d 行有 # 註解:互動式 zsh 貼上會壞(V 變空)" % (f, n))

    @unittest.skipUnless(shutil.which("zsh"), "needs zsh (macOS Terminal's default shell)")
    def test_d5_interactive_zsh_paste_sets_v_and_f(self):
        for f in PASTED:
            with self.subTest(f=f):
                lines = block(f, "sh").splitlines()
                setup = []                                   # 開頭的設定行(NAME=...),到第一個指令為止
                for ln in lines:
                    if not re.match(r"[A-Za-z_][A-Za-z0-9_]*=", ln):
                        break
                    setup.append(ln)
                self.assertTrue(any(ln.startswith("V=") for ln in setup) and any(ln.startswith("F=") for ln in setup), lines)
                paste = "unsetopt interactivecomments\nPS1=''\n" + "\n".join(setup) + '\nprint -r -- "@@V=[$V] F=[$F]"\nexit\n'
                with tempfile.TemporaryDirectory() as home:
                    r = subprocess.run(["zsh", "-f", "-i"], input=paste, capture_output=True, text=True, timeout=30,
                                       env=dict(os.environ, HOME=home, ZDOTDIR=home))
                out = r.stdout + r.stderr
                got = re.search(r"@@V=\[(.*?)\] F=\[(.*?)\]", out)
                self.assertIsNotNone(got, out)
                self.assertEqual(got.group(1), ver_of(f), "V 變空 = 互動 zsh 把 # 當指令\n" + out)
                self.assertEqual(got.group(2), name_of(f), out)
                self.assertNotIn("command not found", out)

class InstallWindowsOrder(unittest.TestCase):
    def test_d3(self):
        for f in PASTED:
            with self.subTest(f=f):
                if f in CMD_PASTED:
                    # Andy 11-16 09:0x: from preview.6 the notes install on Windows with cmd + curl.exe + certutil (no PowerShell)
                    b = block(f, "bat")
                    self.assertNotIn("powershell", b.lower())
                    self.assertNotIn("skip=", b, "certutil 的標題行已被 findstr /v 濾掉,再 skip 會跳掉雜湊行(5d33a M1,Windows 實機驗過)")
                    i_get = b.index("curl.exe -fL -o")
                    i_hash = b.index("certutil -hashfile")
                    i_cmp = b.index('findstr /b /i /c:"%GOT%  %F%"')
                    i_del = b.index('|| (del "%D%\\aibd.exe"')
                    i_run = b.index("--version")
                    self.assertLess(i_get, i_hash)
                    self.assertLess(i_hash, i_cmp)
                    self.assertLess(i_cmp, i_del)
                    self.assertLess(i_del, i_run)
                    self.assertIn('if exist "%D%\\aibd.exe"', b[i_del:i_run])
                    self.assertLess(b.index("set GOT=none"), i_hash)
                    continue
                b = block(f, "powershell")
                lines = [ln.strip() for ln in b.splitlines() if ln.strip()]
                self.assertEqual(lines[0], '$ErrorActionPreference = "Stop"')
                i_none = b.index("if (-not $line) { Remove-Item")
                i_cmp = b.index("if (-not $want -or $want -ne $got) { Remove-Item")
                i_unblock = b.index("Unblock-File")
                i_run = b.index("--version")
                self.assertLess(b.index("Get-FileHash"), i_cmp)
                self.assertLess(i_none, i_cmp)
                self.assertLess(i_cmp, i_unblock)
                self.assertLess(i_unblock, i_run)
                self.assertEqual(b.count("throw"), 2)


if __name__ == "__main__":
    unittest.main()
