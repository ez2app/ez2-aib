//! The mail itself: a fixed subject and fixed sentences; a notice only fills in checked values.
//! Plain text, no HTML, no link.
use crate::notice::{minutes, taiwan, Event, Item, Notice};

pub const SUBJECT: &str = "AIB 通知：你的網站有一筆安全相關的變動";

fn known(s: &str) -> &str {
    if s == "-" {
        "（不明）"
    } else {
        s
    }
}

fn when(s: &str) -> String {
    // checked when the notice was read
    minutes(s).map(taiwan).unwrap_or_default()
}

fn title(e: Event) -> &'static str {
    match e {
        Event::SshKeyAdd => "加了一把 SSH 鑰匙",
        Event::SshKeyExtend => "延長了一把 SSH 鑰匙",
        Event::SshKeyRemove => "撤掉了一把 SSH 鑰匙",
        Event::LoginLinkFirst => "這台電腦第一次從 AIB 登入這個網站的後台",
        Event::SshUserAdd => "加了一位 SSH 使用者",
        Event::SshUserExtend => "延長了一位 SSH 使用者",
        Event::SshUserStop => "永久停用了一位 SSH 使用者",
        Event::SshUserVouch => "重新擔保了一位 SSH 使用者",
        Event::SshUserPause => "暫停了一位 SSH 使用者",
        Event::SshUserResume => "恢復了一位 SSH 使用者",
        Event::ComputerStop => "停用了一台電腦",
    }
}

fn item(i: &Item, out: &mut String) {
    let mut line = |k: &str, v: &str| {
        out.push_str(k);
        out.push('：');
        out.push_str(v);
        out.push('\n');
    };
    line("事情", title(i.event));
    if let Some(v) = &i.domain {
        line("網址", v);
    }
    if let Some(v) = &i.name {
        line("使用者", known(v));
    }
    if let Some(v) = &i.key8 {
        line("鑰匙指紋末 8 碼", v);
    }
    if let Some(v) = &i.until {
        line("到期", &format!("{}（台灣時間）", when(v)));
    }
    if let Some(v) = &i.stopped {
        line("停用的電腦，代號末 4 碼", v);
    }
    if let Some(n) = i.held.filter(|n| *n > 0) {
        line("因此先擋住的 SSH 使用者", &format!("{n} 位，名單在 AIB 裡"));
    }
}

pub fn body(n: &Notice) -> String {
    let mut out = String::new();
    for i in &n.items {
        item(i, &mut out);
        out.push('\n');
    }
    out.push_str(&format!(
        "誰做的：{}\n在哪台電腦，代號末 4 碼：{}\n時間：{}（台灣時間）\n操作代號：{}\n\n",
        known(&n.by),
        n.computer,
        when(&n.at),
        n.op
    ));
    out.push_str(
        "是你或同事做的，就不用理會。\n\
         不是的話，請馬上打開 AIB，停用上面的使用者、鑰匙或電腦；打不開 AIB，就打電話給客服。\n\
         同一個操作代號的信可能會收到兩次，那是同一件事。\n\
         這封信不會請你點連結，也不會問你密碼。\n",
    );
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice::tests::add;
    use serde_json::json;

    #[test]
    fn the_mail_says_what_who_where_and_when() {
        let n = Notice::read(
            add("20261210T060000Z-00000001").to_string().as_bytes(),
            "20261210T060000Z-00000001",
        )
        .unwrap();
        let b = body(&n);
        for w in [
            "加了一位 SSH 使用者",
            "shop.example.com",
            "花店小林",
            "Ab+/1234",
            "2027-03-01 08:00",
            "測試 owner",
            "a1b2",
            "2026-12-10 17:05",
            "20261210T060000Z-00000001",
        ] {
            assert!(b.contains(w), "{w}\n{b}");
        }
        assert!(!b.contains("http") && !b.contains('<') && !b.contains('@'));
    }

    #[test]
    fn a_name_that_is_not_known_is_said_so() {
        let mut v = add("20261210T060000Z-00000001");
        v["items"] = json!([{"event": "ssh-user-stop", "domain": "shop.example.com", "name": "-", "key8": "Ab+/1234"}]);
        let n = Notice::read(v.to_string().as_bytes(), "20261210T060000Z-00000001").unwrap();
        assert!(body(&n).contains("使用者：（不明）"));
    }
}
