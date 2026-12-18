// SPDX-License-Identifier: Apache-2.0
use super::*;

// Both launchers show the same status lines and keep the serving height
// separate from the work in progress.
pub(crate) fn line(name: &str, v: &Value, ru: bool) -> Option<String> {
    let l = |a: &'static str, b: &'static str| if ru { a } else { b };
    let text = |key: &str| v[key].as_str().unwrap_or("");
    let height = v["height"].as_u64().unwrap_or(0);
    Some(match name {
        "waiting_lan" => l(
            "Ожидаю подключения LAN до 30 секунд",
            "Waiting up to 30 seconds for LAN",
        )
        .into(),
        "local_only" => l(
            "Нет частного IPv4. Подключите LAN и перезапустите узел.",
            "No private IPv4. Connect to LAN and restart the node.",
        )
        .into(),
        "discovery" => format!(
            "{} · {}",
            text("scope"),
            l("Поиск узлов GSZKR", "Finding GSZKR nodes")
        ),
        "discovery_retry" => format!(
            "{} · {}",
            text("scope"),
            l(
                "Поиск недоступен. Повтор через 45 с",
                "Discovery unavailable. Retrying in 45 s"
            )
        ),
        "dht" if v["announced"] == true => l(
            "Адрес опубликован в DHT. Входящие подключения зависят от сети.",
            "Announced on DHT. Inbound access depends on your network.",
        )
        .into(),
        "dht" => l(
            "Не удалось объявить адрес в DHT. Повторю позже.",
            "DHT announcement failed. Will retry.",
        )
        .into(),
        "peer" => format!(
            "{}   ·   v2 {}   ·   v1 {}",
            text("peer"),
            height,
            v["v1_height"]
        ),
        "peers" => format!(
            "{} {}",
            l("Узлов GSZKR в сети", "GSZKR peers online"),
            v["count"]
        ),
        "peer_failed" => format!(
            "{}   ·   {}",
            text("peer"),
            l("Комплект не принят", "Set rejected")
        ),
        "received" => format!(
            "{}   ·   {}   ·   {}   ·   {}",
            l("Проверено и сохранено", "Verified and saved"),
            height,
            text("peer"),
            text("folder")
        ),
        "receive_end" if v["ok"] == true => l(
            "Сохранено отдельно от расчёта",
            "Saved separately from local proving",
        )
        .into(),
        "receive_end" => l(
            "Нет доступного проверенного комплекта. Попробуйте позже.",
            "No available verified set. Try again later.",
        )
        .into(),
        "verified" => format!(
            "{} {height}   ·   {} {}   ·   UTXO {}",
            l("Проверено", "Verified"),
            l("ядер", "kernels"),
            v["kernels"],
            v["unspent"]
        ),
        "serving" if text("listen").starts_with("127.") => format!(
            "{} {height}   ·   {}   ·   {}",
            l("Раздаю v2", "Serving v2"),
            l("только этот ПК", "local only"),
            text("listen")
        ),
        "serving" => format!(
            "{} {height}   ·   {}",
            l("Раздаю v2", "Serving v2"),
            text("listen")
        ),
        "target" => format!(
            "{} {}   ·   {} {}",
            l("Вершина", "Tip"),
            v["tip"],
            l("цель", "target"),
            v["target"]
        ),
        "headers" => format!(
            "{} {}–{}   ·   {}   ·   {} {}",
            l("Заголовки", "Headers"),
            v["first"],
            v["last"],
            text("peer"),
            v["traffic"]["header_bytes"],
            l("байт заголовков", "header bytes")
        ),
        "archive" => format!(
            "{} {height}   ·   {}   ·   ↓ {} ↑ {} {}",
            l("Блок", "Block"),
            text("peer"),
            v["received_bytes"],
            v["sent_bytes"],
            l("байт", "bytes")
        ),
        "retry" => l("Повторное подключение через 22 с", "Reconnecting in 22 s").into(),
        "legacy" if height > 0 => format!("GrinSight v1   ·   {height}"),
        "legacy" => l("Только GSZKR v2", "GSZKR v2 only").into(),
        "transition" => format!(
            "M6   ·   {} {}   ·   {} {}",
            l("старых листьев", "old leaves"),
            v["prefix"],
            l("потрачено", "spent"),
            v["removed"]
        ),
        "proving" if text("part") == "M6" => format!(
            "M6   ·   {} {} / {}",
            l("листья", "leaves"),
            v["leaves"],
            v["total"]
        ),
        "proving" => format!("{} {}   ·   {height}", l("Расчёт", "Proving"), text("part")),
        "resumed" | "checkpoint" => format!("{} {height}", l("Промежуточная точка", "Checkpoint")),
        "snapshot" => format!(
            "M6   ·   {}   ·   {} UTXO",
            l("сверка корней", "checking roots"),
            v["unspent"]
        ),
        "prefix" => format!(
            "M6   ·   {} {}",
            l("осталось выходов", "remaining outputs"),
            v["remaining_outputs"]
        ),
        "boundary_index" => format!(
            "PMMR   ·   {} [{}..{})",
            l("хеши для границ", "boundary hashes"),
            v["first"],
            v["end"]
        ),
        "boundary_unavailable" => l(
            "Хеши границ PMMR недоступны. Проверьте журнал изменений узла.",
            "PMMR boundary hashes unavailable. Check the node change log.",
        )
        .into(),
        "sent" => format!(
            "{} {}   ·   {height}   ·   {} {}",
            l("Отдано", "Sent"),
            match v["part"].as_u64()? {
                1 => "catalog",
                3 => "M3",
                5 => "M5",
                0x51 => "M5.1",
                0x62 => l("хеши границы PMMR", "PMMR boundary hashes"),
                _ => "M6",
            },
            v["bytes"],
            l("байт", "bytes")
        ),
        "published" => format!("{} {height}", l("Обновлено", "Updated")),
        "current" => l(
            "Обновлений нет. Следующая проверка через 10 минут.",
            "Up to date. Checking again in 10 minutes.",
        )
        .into(),
        "rejected" => format!(
            "{} {height} · {}",
            l("Отклонено", "Rejected"),
            text("reason")
        ),
        "retrying" => format!(
            "{} · {}",
            l("Повтор через 10 мин", "Retry in 10 min"),
            text("reason")
        ),
        "failure" => format!("{} · {}", l("Ошибка", "Error"), text("detail")),
        _ => return None,
    })
}
