# aib-test 一次跑多檔：給外掛作者的介面（2026-12-23）

兩句話：
1. **只有「上一次跑過、而且沒動到外面」的檔會一起跑。** 其他的（第一次跑的、測試檔剛改過的、會寫檔的、會跑別的程式的）都留在你給的順序裡，輪到它才單獨跑。所以後面要用前面做的東西，一定看得到新的。
2. **一起跑時，只有「綠，而且沒有任何跡象被干擾」才算數；** 其他的都單獨再跑一次，以單獨那次為準。

## 函式

```rust
impl Round<'_> {
    pub fn many(&mut self, items: &[Item], lanes: usize, opts: &Opts,
                on: &mut dyn FnMut(&Event)) -> Result<Vec<Row>, Error>;
}
impl Project {
    pub fn run_lanes(&mut self, items: &[Item], lanes: usize, opts: &Opts,
                     on: &mut dyn FnMut(&Event)) -> Result<Summary, Error>;
}
```

- `lanes` = 同時最多幾支程式。`0`、`1` = 一支接一支，走的就是 `one()` 同一條路，帳本與事件除了時間和 `go` 之外一樣。
- 回來的 `rows` 照 `items` 的順序，一檔一列；事件則是各檔交錯（每檔自己的 `wait` → `run` → 結尾順序不變），靠 `file` / `id` 分辨。**少數檔會有第二個結尾 `norun`／`out-of-order`：以最後一個為準**（見「突然變了」）。
- `on` 永遠在呼叫者自己的執行緒上被叫，一次一個，不必加鎖，也不必是 `Send`。
- `many` 之後照舊要叫 `end()`：`reused` 要等 `end()` 沒有退回東西才算數。
- `Opts` 沒有改（`level`、`fresh`、`stop`、`timeout` 都是每檔各自算）。
- 錯誤：同一檔（同一種跑法）出現兩次 = `Error::Usage`，什麼都不跑；帳本寫不進去 = 全部跑完、事件都給了，最後才回 `Error::Ledger`。
- 命令列：`aib-test run --lanes N`（預設 1）、`--lanes auto`（= 核心數）。

## 範例

```rust
use aib_test::{Event, Level, Opts, Project, State};

let mut p = Project::open(root, state_dir)?;
let items = p.list(&[])?;
let opts = Opts::new(Level::Dev);
let mut on = |e: &Event| println!("{}", serde_json::to_string(e).unwrap());

let mut r = p.round();
let mut rows = r.many(&items, 4, &opts, &mut on)?;
loop {
    let again = r.end();               // 綠燈沿用不成立的，要重跑
    if again.is_empty() { break; }
    let new = r.many(&again, 4, &opts, &mut on)?;
    for n in new {                      // 沒開始的（停止、首紅）不要當成過
        if n.state == State::Wait.code() { return Ok(()); }
        if let Some(old) = rows.iter_mut().find(|o| o.id == n.id) { *old = n; }
    }
}
let ok = rows.iter().all(|r| r.passed() || r.state == State::Reused.code());
```

## 新的欄位與固定字

`Row.together` 和事件的 `together`（空的就不寫出來）：

| 字 | 意思 |
|---|---|
| `red-together` | 一起跑時沒過，單獨跑過了；狀態是單獨那次的 `bit`。另外會有一則 `note` 給人看 |
| `changed-together` | 一起跑時旁邊有檔案變了、它可能讀到；狀態是單獨那次的 `bit` |
| `ran-beside` | 旁邊那支卡住被結束，可能留下做一半的東西；狀態是單獨那次的 `bit`，這個綠跟一般的綠一樣可以沿用 |

單獨跑也紅 = 一般的紅，`together` 是空的。

`cannot`（= 這次的綠不能沿用的原因）多了：

| 字 | 意思 |
|---|---|
| `red-together` | 剛剛才紅過，這次的綠不沿用；下一次單獨跑綠就可以 |

`why` 多了：

| 狀態 | `why` | 意思 |
|---|---|---|
| `wait`（只在回來的 `Row`） | `stopped`、`first-red`、`out-of-order`、`lane-lost` | 還沒開始就停了：被要求停止、已確定第一個紅、有一支忽然變了所以這輪先停、我們自己的執行緒壞掉。沒有事件、帳本也沒有這一行，`go` 是空的 |
| `norun` | `red-together`、`changed-together`、`ran-beside` | 本來要單獨再跑，但已經停了：不算紅也不算過，之前的綠也作廢 |
| `norun` | `out-of-order` | 它自己、旁邊或前面有一支忽然變了，它原本該是紅是綠沒人知道；不算過也不算紅，再跑一輪就準。另外會有一則 `note` |
| `norun` | `lane-lost` | 等它的那條執行緒壞掉；之前的綠作廢 |
| `norun` | `tree-changed`（本來就有的字） | 多一種情況：一起跑時受 git 管的檔變了，單獨跑時沒有人再改它，所以找不到是誰。`detail` 是那些檔名 |

會多聽到的 `note`：「某檔一起跑不綠、單獨綠，之後都單獨跑」；「某個受 git 管的檔在一起跑時變了，單獨跑時沒有看到誰會改它」。

## 誰會變快

- **會變快：** 只讀、只算的測試，和把東西寫在 `mkdtemp` 暫存夾裡的測試。60 個這種小檔：1 條 13.6 秒、4 條 4.8 秒（雲端 Linux，4 核）。
- **第一次不會變快：** 沒有紀錄的、測試檔剛改過的，一律單獨跑，跟一條線一樣久。全新的資料夾（例如雲端每次重新下載）若不留狀態資料夾，就每次都是第一次。
- **不會變快：** 上一次跑過別的程式、或寫到暫存夾以外的測試。它像一道牆：前面的跑完才輪到它，它跑完後面的才開始。所以會寫的和不會寫的穿插排，快不了多少；整套都會寫，就跟一條線一樣久，不會更久。
- 改用 `mkdtemp` 就會變快。

## 突然變了

測試檔沒改、上一次很乖，這一次忽然不乖了（它用的模組改了、讀的資料變了），而且是在一起跑的時候：排在它前面的可能看到不該看到的，排在後面的可能沒看到該看到的。再跑一次也救不回來（只會看到第一次留下的），所以**不猜**：

- 這一輪不再開新的（還沒開始的是 `wait`／`out-of-order`）；它自己、它旁邊還沒跑完的、排在它後面的，都是 `norun`／`out-of-order`。排在前面、它開始前就跑完的照算。
- 結束碼是 4。**下一輪這份清單上的全部一支接一支跑一次**（名單記在 `alone/all`，跑過才劃掉；別的檔不受影響），不管這次改動讓幾支變了，都只多花這一輪；之後乖的又會一起跑。
- 外掛的做法：看到 `out-of-order` 就把整份清單再 `many` 一次，以第二次為準。
- 這一輪已經說 `reused` 的會再看一次（只看、不跑），不成立的也改成 `norun`／`out-of-order`；在這之前已經單獨跑紅的，還是紅。
- 親眼看到它改了 git 管的檔：那一支直接是 `changed-project`。

「乖」＝只在自己的 `mkdtemp` 暫存夾裡寫、做、搬、刪；不跑別的程式、不用 worker、網路、固定號碼的連接埠、不送訊號給別人；不列出專案以外的資料夾（別人的暫存夾就在那裡）。透過連結也算。

## 哪些情況會單獨再跑

1. 沒過，或超時（單獨那次有自己完整的時限，所以卡住的檔最多花兩倍時限；下一輪起它就單獨跑）。
2. 受 git 管的檔、index、commit 變了，或 git 不回答了：當時在跑的全部重跑，不猜是誰。
3. 旁邊那支卡住被結束（`ran-beside`）。
4. 它讀過的東西到結尾已經不一樣。

**找不到是誰改的**（格式化工具、有人正在存檔或 commit）：大家都很乖，受 git 管的檔到最後卻跟開跑前不一樣，當時在跑的每一支都是 `norun`／`tree-changed`。所以整輪絕不會是 0。檔案不會被放回去，因為沒人知道那是誰的東西。改了又變回原樣的，只有一則 `note`。

## 哪些不跟別人一起跑

留在原來的順序裡，輪到才單獨跑：

- 還沒有紀錄的檔，或測試檔跟上一次跑的不一樣。
- 上一次跑不「乖」的檔（見上面）。
- 不是 Node 的跑法（Python、vitest、任何自訂命令）。
- **`release` 全部**：release 不放記錄器，沒有一支看得見，一起跑的結果都不能算。所以 release 開幾條線都跟一條線一樣久。

這只決定什麼時候跑，不決定結果算不算。

`red-together` 的檔記在專案狀態資料夾的 `alone/`，以後每輪都單獨跑；測試檔內容一改就忘掉。在專案外面用固定名字的資料夾、或列出專案外資料夾的檔也記在那裡。

## 停止

- `Stop::FirstRed`：一起跑出現紅 → 不開新的 → 等在跑的結束 → 紅的先單獨跑 → 真的紅才停，綠就繼續。
- 要求停止：在跑的整棵程序樹收掉，回 `norun`/`stopped`；沒開始的是 `wait`/`stopped`。
- 執行緒壞掉或 `on` 自己 panic：等在跑的跑完（最久到它的時限）才回來，不會留下程式或執行緒。

## 注意

- `lanes` 比核心數多一點有時更快；會搶同一個 port 或暫存檔的測試不必自己排開，會被找出來。
- 綠的結尾事件會等旁邊的都跑完才發，因為旁邊那支之後還可能去跑別的程式。所以旁邊有一支很久的，短的會晚一點才變綠。
- 有順序關係的測試（後面的要靠前面的）跟一條線一樣：前面的做完，後面的才開始。
- `run_lanes` 的 `Summary` 欄位沒有變；沒開始的算在 `wait`。
