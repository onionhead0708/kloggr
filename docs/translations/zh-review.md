# Chinese translations: review (#78)

The two Chinese catalogs, built into kloggr as drafts:

- `crates/kloggr-app/locales/zh-CN.toml`: "简体中文 (draft)"
- `crates/kloggr-app/locales/zh-TW.toml`: "繁體中文 (draft)", Taiwan usage

They cover every message of `locales/template.toml`. The owner reviewed them on
2026-12-30 and set the terms below, but isn't a professional translator, so
the language list calls them drafts and **improvements are welcome**.

The same rows are in **`docs/translations/zh-review.xlsx`** (sheets *Terms to
check* and *Messages*, with an *owner notes* column), which Excel opens
directly. To suggest changes, edit the workbook or the TOML files and send a
pull request, or open an issue with the row numbers and the new text.

To try a change without building kloggr, copy the edited catalog to
`~/.config/kloggr/translations/` (it replaces the built-in one of the same
language), choose it in Tools > Options… > General > Language, and restart.

## Sources

| Source | zh-CN | zh-TW | Meaning |
|---|---|---|---|
| `klogg` | 93 | 92 | klogg's translation as is, ignoring `(&X)` accelerators, `...`/`…` and a trailing colon |
| `klogg, edited` | 81 | 82 | klogg has this message, but the catalog differs: shown next to it in the table |
| `new` | 438 | 438 | kloggr-only messages, or klogg's English text differs |

klogg's translations are in klogg's `src/app/i18n/zh_CN.ts` and `zh_TW.ts`,
GPL-3.0-or-later like kloggr.

The zh-TW catalog started from zh-CN, converted with OpenCC (`s2twp`), then
Taiwan terms were put in and the result checked for over-conversions (OpenCC
writes 隻 for 只, 臺 for 台). 著色 and 於 are correct in Taiwan.

## Terms

| English | zh-CN | zh-TW | Notes |
|---|---|---|---|
| file | 文件 | 檔案 | |
| open | 打开 | 開啟 | |
| tab | 标签页 | 分頁 | klogg zh_TW: 標籤; 分頁 is what browsers use in Taiwan |
| view (main view, filtered view) | 视图 | 檢視 | |
| filter, filtered view | 过滤, 过滤视图 | 篩選, 篩選檢視 | Owner's choice (2026-12-30), as klogg: not 过滤器 / 篩選器 |
| predefined filters | 预定过滤 | 預定篩選 | Owner's choice (2026-12-30) |
| highlighter, highlighter set | 高亮规则, 高亮规则集 | 醒目提示規則, 醒目提示規則集 | klogg: 高亮 / 醒目提示 (a highlighter is a rule: pattern + colours) |
| highlight (verb) | 高亮 | 醒目提示 | klogg zh_TW also 醒目顯示 |
| match, matches | 匹配 | 符合, 符合項目 | Taiwan Windows wording |
| mark, marks | 标记 | 標記 | klogg's term; a mark is a bookmarked line |
| color label | 颜色标签 | 顏色標籤 | |
| follow (tail the file) | 跟随 | 追蹤 | zh-TW: owner's choice (2026-12-30) |
| scratchpad | 暂存器 | 便條簿 | zh-TW: owner's choice (2026-12-30); 暫存器 means a CPU register in Taiwan |
| session | 会话 | 工作階段 | klogg's terms |
| favorites | 收藏 | 我的最愛 | klogg zh_TW: 書籤 (bookmarks) |
| note (#136) | 笔记 | 筆記 | 备注 / 備註 is another choice |
| separator (#90) | 分隔线 | 分隔線 | |
| archive | 压缩包 | 壓縮檔 | zh-CN: owner's choice (2026-12-30) |
| auto refresh | 自动刷新 | 自動更新 | zh-TW: owner's choice (2026-12-30) |
| update check (new versions) | 更新, 检查新版本 | 檢查更新 | zh-TW: owner's choice (2026-12-30), so that it doesn't read as auto refresh (自動更新) |
| quick find | 快速查找 | 快速尋找 | |
| search limits | 搜索限制 | 搜尋限制 | klogg's term; 搜索范围 (range) is another choice |
| regex, regular expression | 正则表达式 | 正規表示式 | Taiwan also writes 正規表達式 (klogg) |
| column | 列 | 欄 | In Taiwan 列 is a row: zh-TW uses 欄 for columns |
| freeze columns | 冻结列 | 凍結欄 | |
| overview (bar) | 概览 | 概覽 | |
| wrap around (quick find) | 循环查找 | 循環尋找 | |
| text smoothing: Subpixel / Grayscale | 子像素 / 灰度 | 子畫素 / 灰階 | |

## Other points

- Placeholders (`{file}`, `{count}`…) are kept, and a test checks them; the
  word order around them is Chinese.
- Counts use 个 / 個 and no plural, so `filter(s)` becomes 个过滤.
- `Imported {parts}` is followed by a list that the code joins with ", ".
- Keys (Ctrl, Shift, Enter, Esc) and encoding names are not translated.
- The About text keeps its Markdown links.
- Quotes: “…” in zh-CN, 「…」 in zh-TW.
- "(draft)" in the language names is left in English, so that the language
  list reads the same to everyone; it goes when the catalogs are reviewed by
  more readers.

## All messages

| # | English | zh-CN | zh-TW | Source (CN / TW) | klogg zh_CN / zh_TW |
|---|---|---|---|---|---|
| 1 |  There are {count} older reports next to it. |  旁边还有 {count} 份更早的报告。 |  旁邊還有 {count} 份更早的報告。 | new |  |
| 2 |  There is 1 older report next to it. |  旁边还有 1 份更早的报告。 |  旁邊還有 1 份更早的報告。 | new |  |
| 3 |  — modified {date} |  — 修改于 {date} |  — 修改於 {date} | new |  |
| 4 | (empty) | （空） | （空） | new |  |
| 5 | **kloggr {version}**<br><br>A fast log viewer for very large files.<br><br>[{repo}]({repo})<br><br>kloggr is a Rust rewrite of [klogg](https://github.com/variar/klogg) by Anton Filimonov and contributors, itself a fork of [glogg](https://glogg.bonnefon.org) by Nicolas Bonnefon.<br><br>You may modify and redistribute the program under the terms of the GPL (version 3 or later). | **kloggr {version}**<br><br>快速查看超大日志文件的工具。<br><br>[{repo}]({repo})<br><br>kloggr 是 [klogg](https://github.com/variar/klogg)（Anton Filimonov 及其贡献者开发）的 Rust 重写版，klogg 本身派生自 Nicolas Bonnefon 开发的 [glogg](https://glogg.bonnefon.org)。<br><br>你可以按照 GPL（第 3 版或更高版本）的条款修改和再发布本程序。 | **kloggr {version}**<br><br>快速檢視超大日誌檔案的工具。<br><br>[{repo}]({repo})<br><br>kloggr 是 [klogg](https://github.com/variar/klogg)（Anton Filimonov 及其貢獻者開發）的 Rust 重寫版，klogg 本身派生自 Nicolas Bonnefon 開發的 [glogg](https://glogg.bonnefon.org)。<br><br>你可以按照 GPL（第 3 版或更高版本）的條款修改和再發布本程式。 | new |  |
| 6 | 1 match | 1 个匹配 | 1 個符合項目 | new |  |
| 7 | A session called {name} exists. Replace it? | 已存在名为 {name} 的会话。是否替换？ | 已存在名為 {name} 的工作階段。是否取代？ | new |  |
| 8 | ANSI colours | ANSI 颜色 | ANSI 顏色 | new |  |
| 9 | About kloggr | 关于 kloggr | 關於 kloggr | new |  |
| 10 | Action | 动作 | 動作 | klogg | 动作 / 動作 |
| 11 | Add | 添加 | 新增 | new |  |
| 12 | Add ({key}) | 添加（{key}） | 新增（{key}） | new |  |
| 13 | Add a note on the selected lines | 为选中的行添加笔记 | 為選取的行新增筆記 | new |  |
| 14 | Add a separator under the last line (Ctrl+Enter) | 在最后一行下方添加分隔线（Ctrl+Enter） | 在最後一行下方新增分隔線（Ctrl+Enter） | new |  |
| 15 | Add built-in set | 添加内置集合 | 新增內建集合 | new |  |
| 16 | Add note | 添加笔记 | 新增筆記 | new |  |
| 17 | Add selection to search pattern | 追加选中内容到搜索框 | 追加選取內容到搜尋框 | klogg / klogg, edited | 追加选中内容到搜索框 / 將選取內容加到搜尋模式 |
| 18 | Add the imported filters to the list, or replace the list with them? | 将导入的过滤添加到列表，还是用它们替换列表？ | 將匯入的篩選新增到清單，還是用它們取代清單？ | new |  |
| 19 | Add the new ones | 添加新项 | 新增新項目 | new |  |
| 20 | Add to Favorites | 加入收藏 | 加入我的最愛 | klogg / klogg, edited | 加入收藏 / 加入書籤 |
| 21 | Add to search | 添加到搜索 | 新增到搜尋 | klogg | 添加到搜索(&A) / 新增到搜尋(&A) |
| 22 | Add to the list | 添加到列表 | 新增到清單 | new |  |
| 23 | Added the built-in set {name} | 已添加内置集合 {name} | 已新增內建集合 {name} | new |  |
| 24 | Added {count} filter(s) from {file}; {skipped} already in the list | 已从 {file} 添加 {count} 个过滤；{skipped} 个已在列表中 | 已從 {file} 新增 {count} 個篩選；{skipped} 個已在清單中 | new |  |
| 25 | After | 之后 | 之後 | new |  |
| 26 | Alt+Shift+D cycle | Alt+Shift+D 循环 | Alt+Shift+D 循環 | new |  |
| 27 | Apply | 应用 | 套用 | new |  |
| 28 | Arabic | 阿拉伯语 | 阿拉伯語 | new |  |
| 29 | As text | 作为文本 | 作為文字 | new |  |
| 30 | At most {max} lines can be coloured at once. | 最多只能同时为 {max} 行着色。 | 最多只能同時為 {max} 行著色。 | new |  |
| 31 | Auto | 自动 | 自動 | klogg | 自动 / 自動 |
| 32 | Auto refresh | 自动刷新 | 自動更新 | new |  |
| 33 | Auto-refresh: search new lines (Alt+8) | 自动刷新：搜索新增的行（Alt+8） | 自動更新：搜尋新增的行（Alt+8） | new |  |
| 34 | Background | 背景色 | 背景色 | new |  |
| 35 | Baltic | 波罗的语 | 波羅的語 | new |  |
| 36 | Before | 之前 | 之前 | new |  |
| 37 | Before the part shown | 显示部分之前 | 顯示部分之前 | new |  |
| 38 | Bold font | 粗体 | 粗體 | new |  |
| 39 | CRC32 dec | CRC32 十进制 | CRC32 十進位 | new |  |
| 40 | CRC32 hex | CRC32 十六进制 | CRC32 十六進位 | new |  |
| 41 | Cancel | 取消 | 取消 | new |  |
| 42 | Cannot clear the file: {error} | 无法清空文件：{error} | 無法清空檔案：{error} | new |  |
| 43 | Cannot download {url}: {error} | 无法下载 {url}：{error} | 無法下載 {url}：{error} | new |  |
| 44 | Cannot import {file}: {error} | 无法导入 {file}：{error} | 無法匯入 {file}：{error} | new |  |
| 45 | Cannot open the selection: {error} | 无法打开选中内容：{error} | 無法開啟選取內容：{error} | new |  |
| 46 | Cannot save the clipboard: {error} | 无法保存剪贴板内容：{error} | 無法儲存剪貼簿內容：{error} | new |  |
| 47 | Cannot save the notes: {error} | 无法保存笔记：{error} | 無法儲存筆記：{error} | new |  |
| 48 | Cannot save {file}: {error} | 无法保存 {file}：{error} | 無法儲存 {file}：{error} | new |  |
| 49 | Cannot start "{command}": {error}<br><br>Check the external editor in Options > File. | 无法启动“{command}”：{error}<br><br>请检查“选项 > 文件”中的外部编辑器。 | 無法啟動「{command}」：{error}<br><br>請檢查「選項 > 檔案」中的外部編輯器。 | new |  |
| 50 | Capture groups only | 仅捕获组 | 僅擷取群組 | new |  |
| 51 | Case sensitive | 区分大小写 | 區分大小寫 | new |  |
| 52 | Celtic | 凯尔特语 | 凱爾特語 | new |  |
| 53 | Central European | 中欧语言 | 中歐語言 | new |  |
| 54 | Change… | 更改… | 更改… | new |  |
| 55 | Check files at an interval (for network shares) | 定时检查文件（用于网络共享） | 定時檢查檔案（用於網路共用） | new |  |
| 56 | Check for new versions once a week | 每周检查一次新版本 | 每週自動檢查一次更新 | new |  |
| 57 | Chinese | 中文 | 中文 | new |  |
| 58 | Clear | 清除 | 清除 | new |  |
| 59 | Clear All Lines So Far | 清除目前为止的所有行 | 清除目前為止的所有行 | new |  |
| 60 | Clear File… | 清空文件… | 清空檔案… | klogg, edited | 清空文件内容 / 清除檔案 |
| 61 | Clear List | 清空列表 | 清空清單 | klogg / klogg, edited | 清空列表 / 清空列表 |
| 62 | Clear Separators | 清除分隔线 | 清除分隔線 | new |  |
| 63 | Clear View Only | 仅清空视图 | 僅清空檢視 | new |  |
| 64 | Clear all | 清除全部 | 清除全部 | klogg, edited | 清除全部标记 / 清除全部標記 |
| 65 | Clear all color labels | 清除所有颜色标签 | 清除所有顏色標籤 | klogg, edited / klogg | 清除所有手动高亮标记 / 清除所有顏色標籤 |
| 66 | Clear all lines so far | 清除目前为止的所有行 | 清除目前為止的所有行 | new |  |
| 67 | Clear before this line | 清除此行之前的内容 | 清除此行之前的內容 | new |  |
| 68 | Clear file | 清空文件 | 清空檔案 | klogg, edited | 清空文件内容 / 清除檔案 |
| 69 | Clear file {file}? Its content will be removed from disk. This can't be undone. Clear View Only hides the lines instead, and keeps the file. | 清空文件 {file}？其内容将从磁盘删除，且无法撤销。“仅清空视图”则只隐藏这些行，保留文件。 | 清空檔案 {file}？其內容將從磁碟刪除，且無法撤銷。「僅清空檢視」則只隱藏這些行，保留檔案。 | new |  |
| 70 | Clear search history | 清空搜索历史 | 清空搜尋歷史 | klogg / klogg, edited | 清空搜索历史 / 清除搜尋歷史 |
| 71 | Clear search limits | 清除搜索限制 | 清除搜尋限制 | klogg | 清除搜索限制 / 清除搜尋限制 |
| 72 | Clear selected | 清除所选 | 清除所選 | new |  |
| 73 | Clear the search text | 清除搜索文本 | 清除搜尋文字 | new |  |
| 74 | Close | 关闭 | 關閉 | klogg | 关闭(&C) / 關閉(&C) |
| 75 | Close (Ctrl+W) | 关闭（Ctrl+W） | 關閉（Ctrl+W） | new |  |
| 76 | Close (Esc) | 关闭（Esc） | 關閉（Esc） | new |  |
| 77 | Close All | 全部关闭 | 全部關閉 | klogg, edited / klogg | 关闭所有标签页 / 全部關閉 |
| 78 | Close Others | 关闭其他 | 關閉其他 | klogg, edited | 关闭其他标签页 / 關閉其他標籤 |
| 79 | Close all | 全部关闭 | 全部關閉 | klogg, edited / klogg | 关闭所有标签页 / 全部關閉 |
| 80 | Close all files | 关闭所有文件 | 關閉所有檔案 | klogg | 关闭所有文件 / 關閉所有檔案 |
| 81 | Close buttons on the tabs | 标签页上的关闭按钮 | 分頁上的關閉按鈕 | new |  |
| 82 | Close file | 关闭文件 | 關閉檔案 | klogg | 关闭文件 / 關閉檔案 |
| 83 | Close files to the left | 关闭左侧的文件 | 關閉左側的檔案 | new |  |
| 84 | Close files to the right | 关闭右侧的文件 | 關閉右側的檔案 | new |  |
| 85 | Close other files | 关闭其他文件 | 關閉其他檔案 | new |  |
| 86 | Close others | 关闭其他 | 關閉其他 | klogg, edited | 关闭其他标签页 / 關閉其他標籤 |
| 87 | Close the notes | 关闭笔记 | 關閉筆記 | new |  |
| 88 | Close this | 关闭此标签页 | 關閉此分頁 | klogg, edited | 关闭 / 關閉此標籤 |
| 89 | Close to the left | 关闭左侧标签页 | 關閉左側分頁 | klogg / klogg, edited | 关闭左侧标签页 / 關閉左側標籤 |
| 90 | Close to the right | 关闭右侧标签页 | 關閉右側分頁 | klogg / klogg, edited | 关闭右侧标签页 / 關閉右側標籤 |
| 91 | Color labels | 颜色标签 | 顏色標籤 | klogg | 颜色标签 / 顏色標籤 |
| 92 | Color lines | 行着色 | 行著色 | new |  |
| 93 | Color the selected lines with color 1 | 用颜色 1 标记选中的行 | 用顏色 1 標記選取的行 | new |  |
| 94 | Color the selected lines with color 2 | 用颜色 2 标记选中的行 | 用顏色 2 標記選取的行 | new |  |
| 95 | Color the selected lines with color 3 | 用颜色 3 标记选中的行 | 用顏色 3 標記選取的行 | new |  |
| 96 | Color the selected lines with color 4 | 用颜色 4 标记选中的行 | 用顏色 4 標記選取的行 | new |  |
| 97 | Color the selected lines with color 5 | 用颜色 5 标记选中的行 | 用顏色 5 標記選取的行 | new |  |
| 98 | Color the selected lines with color 6 | 用颜色 6 标记选中的行 | 用顏色 6 標記選取的行 | new |  |
| 99 | Color the selected lines with color 7 | 用颜色 7 标记选中的行 | 用顏色 7 標記選取的行 | new |  |
| 100 | Color the selected lines with color 8 | 用颜色 8 标记选中的行 | 用顏色 8 標記選取的行 | new |  |
| 101 | Color the selected lines with color 9 | 用颜色 9 标记选中的行 | 用顏色 9 標記選取的行 | new |  |
| 102 | Color the selected lines with the next color | 用下一个颜色标记选中的行 | 用下一個顏色標記選取的行 | new |  |
| 103 | Colour every file (Space) | 为每个文件着色（空格） | 為每個檔案著色（空格） | new |  |
| 104 | Colour the background of marked lines | 为已标记行的背景着色 | 為已標記行的背景著色 | new |  |
| 105 | Combine patterns with and, or, not (Alt+7) | 用 and、or、not 组合模式（Alt+7） | 用 and、or、not 組合模式（Alt+7） | new |  |
| 106 | Context lines | 上下文行数 | 上下文行數 | new |  |
| 107 | Control characters | 控制字符 | 控制字元 | new |  |
| 108 | Copied to clipboard | 已复制到剪贴板 | 已複製到剪貼簿 | new |  |
| 109 | Copied to the clipboard | 已复制到剪贴板 | 已複製到剪貼簿 | new |  |
| 110 | Copy | 复制 | 複製 | klogg, edited / klogg | 拷贝(&C) / 複製(&C) |
| 111 | Copy ({key}) | 复制（{key}） | 複製（{key}） | new |  |
| 112 | Copy Path | 复制路径 | 複製路徑 | new |  |
| 113 | Copy file path to clipboard | 复制文件路径到剪贴板 | 複製檔案路徑到剪貼簿 | klogg, edited / klogg | 拷贝当前文件路径到剪贴板 / 複製檔案路徑到剪貼簿 |
| 114 | Copy full path | 复制完整路径 | 複製完整路徑 | klogg, edited / klogg | 拷贝完整路径 / 複製完整路徑 |
| 115 | Copy selection | 复制选中内容 | 複製選取內容 | new |  |
| 116 | Copy with line numbers | 复制并附加行号 | 複製並附加行號 | klogg, edited / klogg | 拷贝并附加行号 / 複製並附加行號 |
| 117 | Could not read file {file}. Remove it from favorites? | 无法读取文件 {file}。是否从收藏中删除？ | 無法讀取檔案 {file}。是否從我的最愛中刪除？ | klogg, edited | 无法读取文件%1, 从收藏夹中删除它? / 無法讀取檔案 %1, 從書籤夾中刪除它? |
| 118 | Could not read file {file}. Remove it from recent files? | 无法读取文件 {file}。是否从最近打开的文件中删除？ | 無法讀取檔案 {file}。是否從最近開啟的檔案中刪除？ | klogg, edited | 无法读取文件%1, 是否从最近的文件中移除？ / 無法讀取檔案 %1, 是否從最近的檔案中移除？ |
| 119 | Count up to | 最多计数到 | 最多計數到 | new |  |
| 120 | Counting ({percent} %) | 正在计数（{percent} %） | 正在計數（{percent} %） | new |  |
| 121 | Ctrl+D cycle | Ctrl+D 循环 | Ctrl+D 循環 | new |  |
| 122 | Ctrl+Tab: most recently used first | Ctrl+Tab：最近使用的优先 | Ctrl+Tab：最近使用的優先 | new |  |
| 123 | Cyrillic | 西里尔文 | 西里爾文 | new |  |
| 124 | Dark | 深色 | 深色 | new |  |
| 125 | Debug | 调试 | 除錯 | new |  |
| 126 | Dec → Hex | 十进制 → 十六进制 | 十進位 → 十六進位 | new |  |
| 127 | Decode URL | URL 解码 | URL 解碼 | new |  |
| 128 | Decrease main view | 缩小主视图 | 縮小主檢視 | klogg, edited | 向下移动窗口分割线 / 減少主要檢視 |
| 129 | Default | 默认 | 預設 | new |  |
| 130 | Default ({font}) | 默认（{font}） | 預設（{font}） | new |  |
| 131 | Delete the note | 删除笔记 | 刪除筆記 | new |  |
| 132 | Delete the notes of files not opened for (days, 0: never) | 删除多久未打开的文件的笔记（天，0：从不） | 刪除多久未開啟的檔案的筆記（天，0：從不） | new |  |
| 133 | Do you want to restore default shortcuts? | 是否恢复默认快捷键？ | 是否恢復預設快捷鍵？ | new |  |
| 134 | Documentation | 文档 | 文件 | klogg | 文档(&D)... / 文件(&D)... |
| 135 | Don't colour the text inside longer words | 不为较长单词内部的文本着色 | 不為較長單字內部的文字著色 | new |  |
| 136 | Downloading {url}… | 正在下载 {url}… | 正在下載 {url}… | klogg | 正在下载 %1 / 正在下載 %1 |
| 137 | Downloading {url}… {done} | 正在下载 {url}… {done} | 正在下載 {url}… {done} | new |  |
| 138 | Duplicate ({key}) | 复制一份（{key}） | 複製一份（{key}） | new |  |
| 139 | Eastern European | 东欧语言 | 東歐語言 | new |  |
| 140 | Edit | 编辑 | 編輯 | klogg | 编辑(&E) / 編輯(&E) |
| 141 | Edit predefined filters… | 编辑预定过滤… | 編輯預定篩選… | new |  |
| 142 | Edit search history… | 编辑搜索历史… | 編輯搜尋歷史… | klogg | 编辑搜索历史 / 編輯搜尋歷史 |
| 143 | Empty transformation | 空转换 | 空轉換 | new |  |
| 144 | Encoding | 编码 | 編碼 | klogg | 编码 / 編碼 |
| 145 | Encoding of new files | 新文件的编码 | 新檔案的編碼 | new |  |
| 146 | Enter, n, F3 | Enter、n、F3 | Enter、n、F3 | new |  |
| 147 | Error | 错误 | 錯誤 | new |  |
| 148 | Error in expression: {error} | 表达式错误：{error} | 表示式錯誤：{error} | new |  |
| 149 | Exclude | 排除 | 排除 | new |  |
| 150 | Exclude from search | 从搜索中排除 | 從搜尋中排除 | klogg, edited | 从搜索中排除所选内容(&E) / 從搜尋中排除所選內容(&E) |
| 151 | Exclude selection from search pattern | 从搜索中排除所选内容 | 從搜尋中排除所選內容 | klogg / klogg, edited | 从搜索中排除所选内容  / 從搜尋模式中排除選取內容  |
| 152 | Exclude: leave out the lines matching a second pattern | 排除：去掉匹配第二个模式的行 | 排除：去掉符合第二個模式的行 | new |  |
| 153 | Exit application | 退出应用 | 結束應用程式 | klogg / klogg, edited | 退出应用 / 退出應用程式 |
| 154 | Export Settings… | 导出设置… | 匯出設定… | new |  |
| 155 | Export settings | 导出设置 | 匯出設定 | new |  |
| 156 | Exported to {file} | 已导出到 {file} | 已匯出到 {file} | new |  |
| 157 | Export… | 导出… | 匯出… | klogg | 导出 / 匯出 |
| 158 | Extend selection down | 向下扩展选择 | 向下擴展選取 | new |  |
| 159 | Extend selection up | 向上扩展选择 | 向上擴展選取 | new |  |
| 160 | External editor | 外部编辑器 | 外部編輯器 | new |  |
| 161 | Extract | 解压 | 解壓縮 | new |  |
| 162 | Extract archives | 解压压缩包 | 解開壓縮檔 | klogg, edited | 自动解压归档 / 自動解壓縮歸檔 |
| 163 | Extract archives without confirmation | 无需确认即解压压缩包 | 無需確認即解開壓縮檔 | klogg, edited | 无需确认即可提取档案 / 無需確認即可提取檔案 |
| 164 | Extract {file} to a temporary folder? | 将 {file} 解压到临时文件夹？ | 將 {file} 解壓縮到臨時資料夾？ | new |  |
| 165 | Extracted to {folder} | 已解压到 {folder} | 已解壓縮到 {folder} | new |  |
| 166 | Extracting {name}… | 正在解压 {name}… | 正在解壓縮 {name}… | klogg, edited / klogg | 正在解压缩 %1 / 正在解壓縮 %1 |
| 167 | Extracting {name}… {percent}% | 正在解压 {name}… {percent}% | 正在解壓縮 {name}… {percent}% | new |  |
| 168 | Failed to extract {file}: {error} | 解压 {file} 失败：{error} | 解壓縮 {file} 失敗：{error} | new |  |
| 169 | Favorites | 收藏 | 我的最愛 | klogg / klogg, edited | 收藏(&F) / 書籤(&F) |
| 170 | File | 文件 | 檔案 | klogg | 文件 / 檔案 |
| 171 | File change monitoring | 文件变化监视 | 檔案變化監視 | klogg, edited | 文件变化时检测 / 檔案變化時偵測 |
| 172 | File time (UTC) | 文件时间（UTC） | 檔案時間（UTC） | new |  |
| 173 | Files | 文件 | 檔案 | new |  |
| 174 | Files whose full path matches a pattern get this set even when it is off. Separate patterns with ;. * stays within a folder, ** crosses folders. | 完整路径匹配某个模式的文件，即使未开启也会使用此集合。用 ; 分隔多个模式。* 只匹配一层文件夹，** 可跨文件夹。 | 完整路徑符合某個模式的檔案，即使未開啟也會使用此集合。用 ; 分隔多個模式。* 只符合一層資料夾，** 可跨資料夾。 | new |  |
| 175 | Filter | 过滤 | 篩選 | new |  |
| 176 | Filter by action or key | 按动作或按键过滤 | 按動作或按鍵篩選 | new |  |
| 177 | Filters | 过滤 | 篩選 | new |  |
| 178 | Find "{text}" | 查找“{text}” | 尋找「{text}」 | new |  |
| 179 | Find "{text}" without "{without}" | 查找“{text}”，不含“{without}” | 尋找「{text}」，不含「{without}」 | new |  |
| 180 | Find in the guide | 在指南中查找 | 在指南中尋找 | new |  |
| 181 | Find next | 查找下一个 | 尋找下一個 | klogg | 查找下一个(&n) / 尋找下一個(&n) |
| 182 | Find next (log view) | 查找下一个（日志视图） | 尋找下一個（日誌檢視） | new |  |
| 183 | Find previous | 查找上一个 | 尋找上一個 | klogg | 查找上一个(&p) / 尋找上一個(&p) |
| 184 | Find previous (log view) | 查找上一个（日志视图） | 尋找上一個（日誌檢視） | new |  |
| 185 | Find selection backward | 向后查找选中内容 | 向後尋找選取內容 | new |  |
| 186 | Find selection forward | 向前查找选中内容 | 向前尋找選取內容 | new |  |
| 187 | Find… | 查找… | 尋找… | klogg | 查找(&F)... / 尋找(&F)... |
| 188 | Focus the results after a search | 搜索后将焦点移到结果 | 搜尋後將焦點移到結果 | new |  |
| 189 | Follow File | 跟随文件 | 追蹤檔案 | klogg, edited | 跟随文件尾部变化(&F) / 跟隨檔案變化(&F) |
| 190 | Follow file | 跟随文件 | 追蹤檔案 | klogg, edited | 跟随文件尾部变化(&F) / 跟隨檔案變化(&F) |
| 191 | Follow file on load | 加载时跟随文件 | 載入時追蹤檔案 | klogg, edited / klogg | 加载时跟踪文件 / 載入時追蹤檔案 |
| 192 | Follow the end of the file (f, F10) | 跟随文件末尾（f、F10） | 追蹤檔案末尾（f、F10） | new |  |
| 193 | Font family | 字体 | 字型 | klogg | 字体:  / 字型:  |
| 194 | Font size | 字号 | 字型大小 | klogg, edited | 大小:  / 大小:  |
| 195 | Font size: "{size}" is not a size from 4 to 72 | 字号：“{size}”不是 4 到 72 之间的大小 | 字型大小：「{size}」不是 4 到 72 之間的大小 | new |  |
| 196 | For Edit > Open in Editor. {file} is the file and {line} the selected line, e.g. code -g {file}:{line} | 用于“编辑 > 在编辑器中打开”。{file} 为文件，{line} 为选中的行，例如 code -g {file}:{line} | 用於「編輯 > 在編輯器中開啟」。{file} 為檔案，{line} 為選取的行，例如 code -g {file}:{line} | new |  |
| 197 | Foreground | 前景色 | 前景色 | new |  |
| 198 | Format FIX | 格式化 FIX | 格式化 FIX | new |  |
| 199 | Format JSON | 格式化 JSON | 格式化 JSON | new |  |
| 200 | Format XML | 格式化 XML | 格式化 XML | new |  |
| 201 | Freeze Columns in Filtered View | 冻结过滤视图中的列 | 凍結篩選檢視中的欄 | new |  |
| 202 | Freeze Columns in Main View | 冻结主视图中的列 | 凍結主檢視中的欄 | new |  |
| 203 | Freeze columns | 冻结列 | 凍結欄 | new |  |
| 204 | Freeze columns in filtered view | 冻结过滤视图中的列 | 凍結篩選檢視中的欄 | new |  |
| 205 | Freeze columns in main view | 冻结主视图中的列 | 凍結主檢視中的欄 | new |  |
| 206 | From Base64 | 从 Base64 解码 | 從 Base64 解碼 | new |  |
| 207 | From Hex | 从十六进制转换 | 從十六進位轉換 | new |  |
| 208 | Full Screen | 全屏 | 全螢幕 | new |  |
| 209 | General | 通用 | 一般 | klogg | 通用 / 一般 |
| 210 | Go to Line… | 跳转到行… | 跳至行… | klogg / klogg, edited | 跳转到行... / 跳至行數... |
| 211 | Grayscale | 灰度 | 灰階 | new |  |
| 212 | Greek | 希腊语 | 希臘語 | new |  |
| 213 | Hebrew | 希伯来语 | 希伯來語 | new |  |
| 214 | Help | 帮助 | 說明 | klogg / klogg, edited | 帮助(&H) / 支援(&H) |
| 215 | Hex → Dec | 十六进制 → 十进制 | 十六進位 → 十進位 | new |  |
| 216 | Hide | 隐藏 | 隱藏 | new |  |
| 217 | Highlight matches | 高亮匹配 | 醒目提示符合項目 | klogg / klogg, edited | 高亮匹配 / 醒目顯示符合項目 |
| 218 | Highlight only match | 仅高亮匹配部分 | 僅醒目提示符合的部分 | klogg, edited | 仅高亮匹配字符 / 僅醒目顯示符合項目 |
| 219 | Highlight text with color 1 | 用颜色 1 高亮文本 | 用顏色 1 醒目提示文字 | klogg, edited | 使用颜色标签1高亮标记 / 用顏色 1 醒目顯示文字 |
| 220 | Highlight text with color 2 | 用颜色 2 高亮文本 | 用顏色 2 醒目提示文字 | klogg, edited | 使用颜色标签2高亮标记 / 用顏色 2 醒目顯示文字 |
| 221 | Highlight text with color 3 | 用颜色 3 高亮文本 | 用顏色 3 醒目提示文字 | klogg, edited | 使用颜色标签3高亮标记 / 用顏色 3 醒目顯示文字 |
| 222 | Highlight text with color 4 | 用颜色 4 高亮文本 | 用顏色 4 醒目提示文字 | klogg, edited | 使用颜色标签4高亮标记 / 用顏色 4 醒目顯示文字 |
| 223 | Highlight text with color 5 | 用颜色 5 高亮文本 | 用顏色 5 醒目提示文字 | klogg, edited | 使用颜色标签5高亮标记 / 用顏色 5 醒目顯示文字 |
| 224 | Highlight text with color 6 | 用颜色 6 高亮文本 | 用顏色 6 醒目提示文字 | klogg, edited | 使用颜色标签6高亮标记 / 用顏色 6 醒目顯示文字 |
| 225 | Highlight text with color 7 | 用颜色 7 高亮文本 | 用顏色 7 醒目提示文字 | klogg, edited | 使用颜色标签7高亮标记 / 用顏色 7 醒目顯示文字 |
| 226 | Highlight text with color 8 | 用颜色 8 高亮文本 | 用顏色 8 醒目提示文字 | klogg, edited | 使用颜色标签8高亮标记 / 用顏色 8 醒目顯示文字 |
| 227 | Highlight text with color 9 | 用颜色 9 高亮文本 | 用顏色 9 醒目提示文字 | klogg, edited | 使用颜色标签9高亮标记 / 用顏色 9 醒目顯示文字 |
| 228 | Highlight text with next color | 用下一个颜色高亮文本 | 用下一個顏色醒目提示文字 | klogg, edited | 使用下一个颜色标签标记 / 用下一個顏色醒目顯示文字 |
| 229 | Highlighter sets | 高亮规则集 | 醒目提示規則集 | new |  |
| 230 | Highlighter sets and color labels ({count}) | 高亮规则集和颜色标签（{count}） | 醒目提示規則集和顏色標籤（{count}） | new |  |
| 231 | Highlighters | 高亮规则 | 醒目提示規則 | klogg, edited | 高亮 / 醒目提示 |
| 232 | Highlighters (the first match wins) | 高亮规则（第一个匹配的生效） | 醒目提示規則（第一個符合項目的生效） | new |  |
| 233 | Highlighters, filters and history already here: | 已有的高亮规则、过滤和历史： | 已有的醒目提示規則、篩選和歷史： | new |  |
| 234 | Highlighters… | 高亮规则… | 醒目提示規則… | klogg, edited | 高亮 / 醒目提示 |
| 235 | Ignore case | 忽略大小写 | 忽略大小寫 | klogg | 忽略大小写 / 忽略大小寫 |
| 236 | Import | 导入 | 匯入 | klogg | 导入 / 匯入 |
| 237 | Import Settings… | 导入设置… | 匯入設定… | new |  |
| 238 | Import filters from {file} | 从 {file} 导入过滤 | 從 {file} 匯入篩選 | new |  |
| 239 | Import from URL… | 从 URL 导入… | 從 URL 匯入… | new |  |
| 240 | Import from klogg | 从 klogg 导入 | 從 klogg 匯入 | new |  |
| 241 | Import from klogg… | 从 klogg 导入… | 從 klogg 匯入… | new |  |
| 242 | Import settings | 导入设置 | 匯入設定 | new |  |
| 243 | Imported {count} filter(s) from {file} | 已从 {file} 导入 {count} 个过滤 | 已從 {file} 匯入 {count} 個篩選 | new |  |
| 244 | Imported {count} highlighter set(s) | 已导入 {count} 个高亮规则集 | 已匯入 {count} 個醒目提示規則集 | new |  |
| 245 | Imported {parts} | 已导入{parts} | 已匯入{parts} | new |  |
| 246 | Import… | 导入… | 匯入… | klogg | 导入 / 匯入 |
| 247 | Increase main view | 放大主视图 | 放大主檢視 | klogg, edited | 向下移动窗口分割线 / 增加主要檢視 |
| 248 | Incremental | 增量 | 增量 | klogg | 增量 / 增量 |
| 249 | Info | 信息 | 資訊 | new |  |
| 250 | Insert Separator | 插入分隔线 | 插入分隔線 | new |  |
| 251 | Insert separator | 插入分隔线 | 插入分隔線 | new |  |
| 252 | Interval (ms) | 间隔（毫秒） | 間隔（毫秒） | new |  |
| 253 | Inverse match (Alt+6) | 反向匹配（Alt+6） | 反向符合（Alt+6） | new |  |
| 254 | Japanese | 日语 | 日語 | new |  |
| 255 | Jump to bottom | 跳转到底部 | 跳至底部 | new |  |
| 256 | Jump to end of line | 跳转到行尾 | 跳至行尾 | new |  |
| 257 | Jump to line | 跳转到行 | 跳至行 | klogg, edited | 跳转到指定行 / 跳至行數 |
| 258 | Jump to line number typed before | 跳转到之前输入的行号 | 跳至之前輸入的行號 | new |  |
| 259 | Jump to next mark | 跳转到下一个标记 | 跳至下一個標記 | klogg, edited | 跳转到下一处标记行 / 跳到下一個標記 |
| 260 | Jump to next separator | 跳转到下一条分隔线 | 跳至下一條分隔線 | new |  |
| 261 | Jump to previous mark | 跳转到上一个标记 | 跳至上一個標記 | klogg, edited | 跳转到上一处标记行 / 跳到上一個標記 |
| 262 | Jump to previous separator | 跳转到上一条分隔线 | 跳至上一條分隔線 | new |  |
| 263 | Jump to right of screen | 跳转到屏幕右侧 | 跳至螢幕右側 | new |  |
| 264 | Jump to start of line | 跳转到行首 | 跳至行首 | new |  |
| 265 | Jump to top | 跳转到顶部 | 跳至頂部 | new |  |
| 266 | Keep these results and show the next search in a new tab (Alt+9) | 保留这些结果，在新标签页中显示下一次搜索（Alt+9） | 保留這些結果，在新分頁中顯示下一次搜尋（Alt+9） | new |  |
| 267 | Kept in memory only: this note won't be here when the file is opened again. Export to keep it. | 仅保存在内存中：再次打开文件时这条笔记将不复存在。导出即可保留。 | 僅儲存在記憶體中：再次開啟檔案時這條筆記將不復存在。匯出即可保留。 | new |  |
| 268 | Korean | 韩语 | 韓語 | new |  |
| 269 | Language | 语言 | 語言 | klogg | 语言 / 語言 |
| 270 | Last tab | 最后一个标签页 | 最後一個分頁 | new |  |
| 271 | Last {size}… | 最后 {size}… | 最後 {size}… | new |  |
| 272 | Later | 稍后 | 稍後 | new |  |
| 273 | Leave out the lines matching this | 去掉匹配此内容的行 | 去掉符合此內容的行 | new |  |
| 274 | Light | 浅色 | 淺色 | new |  |
| 275 | Line Numbers in Filtered View | 过滤视图中的行号 | 篩選檢視中的行號 | klogg | 过滤视图中的行号(&n) / 篩選檢視中的行號(&n) |
| 276 | Line Numbers in Main View | 主视图中的行号 | 主檢視中的行號 | klogg | 主视图中的行号(&n) / 主檢視中的行號(&n) |
| 277 | Line number | 行号 | 行號 | new |  |
| 278 | Line numbers in filtered view | 过滤视图中的行号 | 篩選檢視中的行號 | klogg | 过滤视图中的行号(&n) / 篩選檢視中的行號(&n) |
| 279 | Line numbers in main view | 主视图中的行号 | 主檢視中的行號 | klogg | 主视图中的行号(&n) / 主檢視中的行號(&n) |
| 280 | Line {line} | 第 {line} 行 | 第 {line} 行 | new |  |
| 281 | Line {line}, column {column} | 第 {line} 行，第 {column} 列 | 第 {line} 行，第 {column} 欄 | new |  |
| 282 | Line {line}, column {column}, {count} selected | 第 {line} 行，第 {column} 列，已选 {count} 个字符 | 第 {line} 行，第 {column} 欄，已選 {count} 個字元 | new |  |
| 283 | Lines after | 之后的行数 | 之後的行數 | new |  |
| 284 | Lines before | 之前的行数 | 之前的行數 | new |  |
| 285 | Lines shown after each match (like grep -A) | 每个匹配之后显示的行数（类似 grep -A） | 每個符合項目之後顯示的行數（類似 grep -A） | new |  |
| 286 | Lines shown before each match (like grep -B) | 每个匹配之前显示的行数（类似 grep -B） | 每個符合項目之前顯示的行數（類似 grep -B） | new |  |
| 287 | Lines shown below (v / shift-v) | 下方显示的行（v / shift-v） | 下方顯示的行（v / shift-v） | new |  |
| 288 | Lines {first}–{last} | 第 {first}–{last} 行 | 第 {first}–{last} 行 | new |  |
| 289 | Load last session | 加载上次的会话 | 載入上次的工作階段 | klogg, edited | 加载最后的会话 / 載入最後的工作階段 |
| 290 | Log changed: this note's line can't be found | 日志已变更：找不到这条笔记所在的行 | 日誌已變更：找不到這條筆記所在的行 | new |  |
| 291 | Logging | 日志 | 日誌 | klogg | 日志 / 日誌 |
| 292 | Logical combining | 逻辑组合 | 邏輯組合 | new |  |
| 293 | Mark | 标记 | 標記 | klogg | 标记(&M) / 標記(&M) |
| 294 | Mark colour | 标记颜色 | 標記顏色 | new |  |
| 295 | Mark selected lines | 标记选中的行 | 標記選取的行 | new |  |
| 296 | Marks | 仅标记 | 僅標記 | klogg | 仅标记 / 僅標記 |
| 297 | Marks and matches | 标记和匹配 | 標記和符合項目 | klogg | 标记和匹配 / 標記和符合項目 |
| 298 | Marks and selection | 标记与选择 | 標記與選取 | new |  |
| 299 | Match case | 区分大小写 | 區分大小寫 | klogg, edited / klogg | 匹配大小写 / 區分大小寫 |
| 300 | Match case (Alt+4) | 区分大小写（Alt+4） | 區分大小寫（Alt+4） | new |  |
| 301 | Match highlight colour | 匹配高亮颜色 | 符合醒目提示顏色 | new |  |
| 302 | Matches | 仅匹配 | 僅符合項目 | klogg | 仅匹配 / 僅符合項目 |
| 303 | Maximize window | 最大化窗口 | 最大化視窗 | new |  |
| 304 | Minimize window | 最小化窗口 | 最小化視窗 | new |  |
| 305 | Monospace | 等宽 | 等寬 | new |  |
| 306 | Move down | 下移 | 下移 | new |  |
| 307 | Move down ({key}) | 下移（{key}） | 下移（{key}） | new |  |
| 308 | Move selection down | 向下移动选择 | 向下移動選取 | klogg, edited / klogg | 向下移动 / 向下移動選取 |
| 309 | Move selection up | 向上移动选择 | 向上移動選取 | klogg, edited / klogg | 向上移动 / 向上移動選取 |
| 310 | Move up | 上移 | 上移 | new |  |
| 311 | Move up ({key}) | 上移（{key}） | 上移（{key}） | new |  |
| 312 | Name | 名称 | 名稱 | klogg | 名称 / 名稱 |
| 313 | New Highlighter set | 新建高亮规则集 | 新增醒目提示規則集 | new |  |
| 314 | New Window | 新建窗口 | 開新視窗 | klogg | 新建窗口(&N) / 開新視窗(&N) |
| 315 | New tab (Ctrl+N) | 新标签页（Ctrl+N） | 新分頁（Ctrl+N） | new |  |
| 316 | Next | 下一个 | 下一個 | new |  |
| 317 | Next (Enter) | 下一个（Enter） | 下一個（Enter） | new |  |
| 318 | Next Separator | 下一条分隔线 | 下一條分隔線 | new |  |
| 319 | Next color | 下一个颜色 | 下一個顏色 | new |  |
| 320 | Next filtered view visibility | 下一种过滤视图显示方式 | 下一種篩選檢視顯示方式 | new |  |
| 321 | Next separator ({key}) | 下一条分隔线（{key}） | 下一條分隔線（{key}） | new |  |
| 322 | Next tab | 下一个标签页 | 下一個分頁 | new |  |
| 323 | No | 否 | 否 | new |  |
| 324 | No action or key matches the filter | 没有与过滤条件匹配的动作或按键 | 沒有與篩選條件符合的動作或按鍵 | new |  |
| 325 | No filters yet: click Add | 还没有过滤：点击“添加” | 還沒有篩選：點選「新增」 | new |  |
| 326 | No highlighter set | 无高亮规则集 | 無醒目提示規則集 | new |  |
| 327 | No highlighter sets yet: click + | 还没有高亮规则集：点击 + | 還沒有醒目提示規則集：點選 + | new |  |
| 328 | No highlighters yet: click + | 还没有高亮规则：点击 + | 還沒有醒目提示規則：點選 + | new |  |
| 329 | No open file matches | 没有匹配的已打开文件 | 沒有符合的已開啟檔案 | new |  |
| 330 | No predefined filters | 没有预定过滤 | 沒有預定篩選 | new |  |
| 331 | No recent searches | 没有最近的搜索 | 沒有最近的搜尋 | new |  |
| 332 | None | 无 | 無 | klogg | 无 / 無 |
| 333 | Not a line number | 不是行号 | 不是行號 | new |  |
| 334 | Not found | 未找到 | 未找到 | new |  |
| 335 | Not saved | 未保存 | 未儲存 | new |  |
| 336 | Notes | 笔记 | 筆記 | new |  |
| 337 | Notes ({count}) | 笔记（{count}） | 筆記（{count}） | new |  |
| 338 | Notes: "{value}" is not a number of days from 0 to {max} | 笔记：“{value}”不是 0 到 {max} 之间的天数 | 筆記：「{value}」不是 0 到 {max} 之間的天數 | new |  |
| 339 | OK | 确定 | 確定 | new |  |
| 340 | Occurrence colour | 出现位置颜色 | 出現位置顏色 | new |  |
| 341 | One search per line, most recent first | 每行一个搜索，最近的在前 | 每行一個搜尋，最近的在前 | new |  |
| 342 | Open | 打开 | 開啟 | klogg | 打开(&O)... / 開啟(&O)... |
| 343 | Open Containing Folder | 打开所在文件夹 | 開啟所在資料夾 | klogg, edited / klogg | 打开包含此文件的文件夹 / 開啟所在資料夾 |
| 344 | Open File… | 打开文件… | 開啟檔案… | klogg | 打开文件 / 開啟檔案 |
| 345 | Open Last | 打开末尾 | 開啟末尾 | new |  |
| 346 | Open Last sizes (MB) | “打开末尾”的大小（MB） | 「開啟末尾」的大小（MB） | new |  |
| 347 | Open Last sizes: "{value}" is not 1 to {count} numbers of MB from {min} to {max} | “打开末尾”的大小：“{value}”不是 1 到 {count} 个介于 {min} 和 {max} 之间的 MB 数 | 「開啟末尾」的大小：「{value}」不是 1 到 {count} 個介於 {min} 和 {max} 之間的 MB 數 | new |  |
| 348 | Open Last {size} | 打开末尾 {size} | 開啟末尾 {size} | new |  |
| 349 | Open Recent | 最近打开 | 最近開啟 | klogg, edited | 最近打开文件 / 最近開啟檔案 |
| 350 | Open archive | 打开压缩包 | 開啟壓縮檔 | new |  |
| 351 | Open containing folder | 打开所在文件夹 | 開啟所在資料夾 | klogg, edited / klogg | 打开包含此文件的文件夹 / 開啟所在資料夾 |
| 352 | Open download page | 打开下载页面 | 開啟下載頁面 | new |  |
| 353 | Open file | 打开文件 | 開啟檔案 | klogg | 打开文件 / 開啟檔案 |
| 354 | Open file from URL | 从 URL 打开文件 | 從 URL 開啟檔案 | klogg, edited / klogg | 打开URL作为日志文件 / 從 URL 開啟檔案 |
| 355 | Open file from archive | 从压缩包中打开文件 | 從壓縮檔中開啟檔案 | klogg | 从压缩包中打开文件 / 從壓縮檔中開啟檔案 |
| 356 | Open file in editor | 在编辑器中打开文件 | 在編輯器中開啟檔案 | klogg, edited / klogg | 在编辑器中打开 / 在編輯器中開啟檔案 |
| 357 | Open from Clipboard | 从剪贴板打开 | 從剪貼簿開啟 | klogg | 从剪贴板打开 / 從剪貼簿開啟 |
| 358 | Open from URL | 从 URL 打开 | 從 URL 開啟 | klogg, edited | 从URL中打开... / 從 URL 中開啟... |
| 359 | Open from URL… | 从 URL 打开… | 從 URL 開啟… | klogg, edited | 从URL中打开... / 從 URL 中開啟... |
| 360 | Open in Editor | 在编辑器中打开 | 在編輯器中開啟 | klogg | 在编辑器中打开 / 在編輯器中開啟 |
| 361 | Open in Editor asked the system to open the file, and the system opened it in kloggr. Set the editor to use in Options > File > External editor. | “在编辑器中打开”请求系统打开该文件，而系统用 kloggr 打开了它。请在“选项 > 文件 > 外部编辑器”中设置要使用的编辑器。 | 「在編輯器中開啟」請求系統開啟該檔案，而系統用 kloggr 打開了它。請在「選項 > 檔案 > 外部編輯器」中設定要使用的編輯器。 | new |  |
| 362 | Open new window | 打开新窗口 | 開啟新視窗 | klogg, edited | 在新的窗口打开 / 開新視窗 |
| 363 | Open quick find | 打开快速查找 | 開啟快速尋找 | klogg, edited / klogg | 打开快速搜索 / 開啟快速尋找 |
| 364 | Open scratchpad | 打开暂存器 | 開啟便條簿 | klogg / klogg, edited | 打开暂存器 / 開啟便條 |
| 365 | Open selection in new tab | 在新标签页中打开选中内容 | 在新分頁中開啟選取內容 | new |  |
| 366 | Opened Files | 已打开的文件 | 已開啟的檔案 | klogg, edited | 已打开文件 / 已開啟檔案 |
| 367 | Open… | 打开… | 開啟… | klogg | 打开(&O)... / 開啟(&O)... |
| 368 | Options | 选项 | 選項 | new |  |
| 369 | Options and shortcuts | 选项和快捷键 | 選項和快捷鍵 | new |  |
| 370 | Options… | 选项… | 選項… | new |  |
| 371 | Other fonts | 其他字体 | 其他字型 | new |  |
| 372 | Overview | 概览 | 概覽 | new |  |
| 373 | Page down | 向下翻页 | 向下翻頁 | new |  |
| 374 | Page up | 向上翻页 | 向上翻頁 | new |  |
| 375 | Paste ({key}) | 粘贴（{key}） | 貼上（{key}） | new |  |
| 376 | Paste text from clipboard | 从剪贴板粘贴文本 | 從剪貼簿貼上文字 | klogg, edited / klogg | 粘贴 / 從剪貼簿貼上文字 |
| 377 | Paste text here, or send a log view's selection with Ctrl+Z | 在此粘贴文本，或用 Ctrl+Z 发送日志视图中的选中内容 | 在此貼上文字，或用 Ctrl+Z 傳送日誌檢視中的選取內容 | new |  |
| 378 | Pattern | 模式 | 模式 | klogg, edited / klogg | 匹配的值 / 模式 |
| 379 | Pattern: {pattern} | 模式：{pattern} | 模式：{pattern} | new |  |
| 380 | Polling interval: "{value}" is not a number of milliseconds from {min} to {max} | 轮询间隔：“{value}”不是 {min} 到 {max} 之间的毫秒数 | 輪詢間隔：「{value}」不是 {min} 到 {max} 之間的毫秒數 | new |  |
| 381 | Predefined Filters… | 预定过滤… | 預定篩選… | klogg, edited | 预定义的过滤器 / 預設篩選器 |
| 382 | Predefined filters | 预定过滤 | 預定篩選 | klogg, edited | 预定义的过滤器 / 預設篩選器 |
| 383 | Predefined filters ({count}) | 预定过滤（{count}） | 預定篩選（{count}） | new |  |
| 384 | Preferences | 首选项 | 偏好設定 | klogg | 首选项(&P)... / 偏好設定(&P)... |
| 385 | Press new key combination | 请按下新的组合键 | 請按下新的組合鍵 | new |  |
| 386 | Previous | 上一个 | 上一個 | new |  |
| 387 | Previous (Shift+Enter) | 上一个（Shift+Enter） | 上一個（Shift+Enter） | new |  |
| 388 | Previous Separator | 上一条分隔线 | 上一條分隔線 | new |  |
| 389 | Previous filtered view visibility | 上一种过滤视图显示方式 | 上一種篩選檢視顯示方式 | new |  |
| 390 | Previous separator ({key}) | 上一条分隔线（{key}） | 上一條分隔線（{key}） | new |  |
| 391 | Previous tab | 上一个标签页 | 上一個分頁 | new |  |
| 392 | Primary shortcut | 主快捷键 | 主快捷鍵 | klogg, edited | 首选快捷键 / 主要快捷鍵 |
| 393 | Quick find | 快速查找 | 快速尋找 | new |  |
| 394 | Quick find backward | 向后快速查找 | 向後快速尋找 | klogg | 向后快速查找 / 向後快速尋找 |
| 395 | Quick find count: "{value}" is not a number from {min} to {max} | 快速查找计数：“{value}”不是 {min} 到 {max} 之间的数字 | 快速尋找計數：「{value}」不是 {min} 到 {max} 之間的數字 | new |  |
| 396 | Quick find forward | 向前快速查找 | 向前快速尋找 | klogg | 向前快速查找 / 向前快速尋找 |
| 397 | Quit | 退出 | 結束 | klogg / klogg, edited | 退出 / 退出 |
| 398 | Reached beginning of file, continued from the end. | 已到达文件开头，从末尾继续。 | 已到達檔案開頭，從末尾繼續。 | new |  |
| 399 | Reached beginning of file, no occurrence found. | 已到达文件开头，未找到。 | 已到達檔案開頭，未找到。 | new |  |
| 400 | Reached end of file, continued from the beginning. | 已到达文件末尾，从开头继续。 | 已到達檔案末尾，從開頭繼續。 | new |  |
| 401 | Reached end of file, no occurrence found. | 已到达文件末尾，未找到。 | 已到達檔案末尾，未找到。 | new |  |
| 402 | Recent files | 最近打开的文件 | 最近開啟的檔案 | klogg, edited | 最近打开文件 / 最近開啟檔案 |
| 403 | Recent files: "{value}" is not a number from 1 to {max} | 最近打开的文件：“{value}”不是 1 到 {max} 之间的数字 | 最近開啟的檔案：「{value}」不是 1 到 {max} 之間的數字 | new |  |
| 404 | Recent searches | 最近的搜索 | 最近的搜尋 | new |  |
| 405 | Regex | 正则 | 正規表示式 | klogg, edited | 正则表达式 / 正規表達式 |
| 406 | Regular expression | 正则表达式 | 正規表示式 | new |  |
| 407 | Regular expressions | 正则表达式 | 正規表示式 | new |  |
| 408 | Release focus from view | 让视图释放焦点 | 讓檢視釋放焦點 | klogg, edited | 主窗口与结果窗焦点切换 / 從視窗釋放焦點 |
| 409 | Reload | 重新加载 | 重新載入 | klogg | 重新加载(&R) / 重新載入(&R) |
| 410 | Reload file | 重新加载文件 | 重新載入檔案 | klogg | 重新加载文件 / 重新載入檔案 |
| 411 | Remove | 移除 | 移除 | new |  |
| 412 | Remove ({key}) | 移除（{key}） | 移除（{key}） | new |  |
| 413 | Remove Session… | 删除会话… | 刪除工作階段… | new |  |
| 414 | Remove from Favorites… | 从收藏中移除… | 從我的最愛中移除… | klogg / klogg, edited | 从收藏中移除 / 從書籤中移除 |
| 415 | Remove from favorites | 从收藏中移除 | 從我的最愛中移除 | klogg / klogg, edited | 从收藏中移除 / 從書籤中移除 |
| 416 | Remove session | 删除会话 | 刪除工作階段 | new |  |
| 417 | Remove the color of the selected lines | 清除选中行的颜色 | 清除選取行的顏色 | new |  |
| 418 | Rename tab | 重命名标签页 | 重新命名分頁 | klogg / klogg, edited | 重命名标签页 / 重新命名標籤 |
| 419 | Replace | 替换 | 取代 | new |  |
| 420 | Replace scratchpad | 替换暂存器 | 取代便條簿 | klogg / klogg, edited | 替换暂存器 / 取代便條 |
| 421 | Replace scratchpad with selection | 将暂存器内容替换为选中内容 | 將便條簿內容取代為選取內容 | klogg / klogg, edited | 将暂存器内容替换为选中内容 / 用選取內容替換便條 |
| 422 | Replace search | 替换搜索 | 取代搜尋 | klogg, edited | 替换(&R) / 取代(&R) |
| 423 | Replace search pattern with selection | 将搜索框内容替换为选中内容 | 將搜尋框內容取代為選取內容 | klogg / klogg, edited | 将搜索框内容替换为选中内容 / 用選取內容替換搜尋模式 |
| 424 | Replace the list | 替换列表 | 取代清單 | new |  |
| 425 | Replace them | 替换它们 | 取代它們 | new |  |
| 426 | Report Issue… | 报告问题… | 回報問題… | klogg | 报告问题... / 回報問題... |
| 427 | Report issue | 报告问题 | 回報問題 | klogg | 报告问题... / 回報問題... |
| 428 | Reset tab name | 恢复标签页名称 | 恢復分頁名稱 | klogg / klogg, edited | 恢复标签页名称 / 重設標籤名稱 |
| 429 | Restore Default Shortcuts | 恢复默认快捷键 | 恢復預設快捷鍵 | new |  |
| 430 | Restore defaults | 恢复默认值 | 恢復預設值 | new |  |
| 431 | Run the restored searches | 运行恢复的搜索 | 執行恢復的搜尋 | new |  |
| 432 | Sample | 预览 | 預覽 | new |  |
| 433 | Save | 保存 | 儲存 | new |  |
| 434 | Save Session As… | 会话另存为… | 工作階段另存為… | new |  |
| 435 | Save as predefined filter | 保存为预定过滤 | 儲存為預定篩選 | new |  |
| 436 | Save search as filter… | 将搜索保存为过滤… | 將搜尋儲存為篩選… | new |  |
| 437 | Save selected to file… | 保存选中内容到文件… | 儲存選取內容到檔案… | klogg | 保存选中内容到文件 / 儲存選取內容到檔案 |
| 438 | Save session | 保存会话 | 儲存工作階段 | new |  |
| 439 | Save splitter position | 保存分隔条位置 | 儲存分隔條位置 | klogg, edited | 设置为默认窗口分割线位置 / 儲存分隔線位置 |
| 440 | Save these settings in one file, to import them on another computer. | 将这些设置保存到一个文件中，以便在另一台计算机上导入。 | 將這些設定儲存到一個檔案中，以便在另一台電腦上匯入。 | new |  |
| 441 | Save to file | 保存到文件 | 儲存到檔案 | klogg | 保存到文件 / 儲存到檔案 |
| 442 | Save to file… | 保存到文件… | 儲存到檔案… | klogg | 保存到文件 / 儲存到檔案 |
| 443 | Scratchpad | 暂存器 | 便條簿 | klogg / klogg, edited | 暂存器 / 便條 |
| 444 | Scratchpad {number} | 暂存器 {number} | 便條簿 {number} | new |  |
| 445 | Scroll left | 向左滚动 | 向左捲動 | klogg | 向左滚动 / 向左捲動 |
| 446 | Scroll right | 向右滚动 | 向右捲動 | klogg | 向右滚动 / 向右捲動 |
| 447 | Search | 搜索 | 搜尋 | klogg | 搜索 / 搜尋 |
| 448 | Search (Enter) | 搜索（Enter） | 搜尋（Enter） | new |  |
| 449 | Search fonts | 搜索字体 | 搜尋字型 | new |  |
| 450 | Search history | 搜索历史 | 搜尋歷史 | klogg | 搜索历史： / 搜尋歷史： |
| 451 | Search history ({count}) | 搜索历史（{count}） | 搜尋歷史（{count}） | new |  |
| 452 | Search history size | 搜索历史条数 | 搜尋歷史條數 | klogg, edited | 保存搜索历史行数: / 儲存搜尋歷史行數： |
| 453 | Search history size: "{value}" is not a number from 1 to 1000 | 搜索历史条数：“{value}”不是 1 到 1000 之间的数字 | 搜尋歷史條數：「{value}」不是 1 到 1000 之間的數字 | new |  |
| 454 | Search in progress ({percent} %)… {matches} found so far. | 正在搜索（{percent} %）… 目前已找到 {matches} 个。 | 正在搜尋（{percent} %）… 目前已找到 {matches} 個。 | new |  |
| 455 | Search in progress… | 正在搜索… | 正在搜尋… | new |  |
| 456 | Search limits | 搜索限制 | 搜尋限制 | new |  |
| 457 | Search options for new files | 新文件的搜索选项 | 新檔案的搜尋選項 | new |  |
| 458 | Search stopped | 搜索已停止 | 搜尋已停止 | new |  |
| 459 | Searching (position {percent} %) | 正在搜索（位置 {percent} %） | 正在搜尋（位置 {percent} %） | klogg, edited | 查找 （位置 %1 %） / 搜尋中（位置 %1 %） |
| 460 | Secondary shortcut | 备用快捷键 | 備用快捷鍵 | klogg, edited | 备选快捷键 / 次要快捷鍵 |
| 461 | Select All | 全选 | 全選 | klogg, edited / klogg | 选择全部 / 全選 |
| 462 | Select all | 全选 | 全選 | klogg, edited / klogg | 选择全部 / 全選 |
| 463 | Select text with the mouse to make a note on it. | 用鼠标选中文本，即可为其添加笔记。 | 用滑鼠選取文字，即可為其新增筆記。 | new |  |
| 464 | Selection | 选中内容 | 選取內容 | new |  |
| 465 | Selection colour | 选中颜色 | 選取顏色 | new |  |
| 466 | Selection too large | 选中内容过大 | 選取內容過大 | new |  |
| 467 | Send selection to scratchpad | 将选中内容发送到暂存器 | 將選取內容傳送到便條簿 | klogg, edited | 追加选中内容到暂存器 / 將選取內容送到便條 |
| 468 | Send to scratchpad | 发送到暂存器 | 傳送到便條簿 | klogg, edited | 追加到暂存器 / 傳送到便條 |
| 469 | Session | 会话 | 工作階段 | new |  |
| 470 | Sessions | 会话 | 工作階段 | new |  |
| 471 | Set focus to search input | 聚焦到搜索框 | 聚焦到搜尋框 | klogg / klogg, edited | 聚焦到搜索框 / 設定焦點到搜尋輸入 |
| 472 | Set search end | 设置搜索终点 | 設定搜尋終點 | klogg | 设置搜索终点 / 設定搜尋終點 |
| 473 | Set search start | 设置搜索起点 | 設定搜尋起點 | klogg | 设置搜索起点 / 設定搜尋起點 |
| 474 | Set selection end | 设置选择终点 | 設定選取終點 | klogg | 设置选择终点 / 設定選取終點 |
| 475 | Set selection start | 设置选择起点 | 設定選取起點 | klogg | 设置选择起点 / 設定選取起點 |
| 476 | Settings from {file} (kloggr {version}): | {file} 中的设置（kloggr {version}）： | {file} 中的設定（kloggr {version}）： | new |  |
| 477 | Settings saved to {file} | 设置已保存到 {file} | 設定已儲存到 {file} | new |  |
| 478 | Shift+Enter, N, Shift+F3 | Shift+Enter、N、Shift+F3 | Shift+Enter、N、Shift+F3 | new |  |
| 479 | Shortcut | 快捷键 | 快捷鍵 | new |  |
| 480 | Shortcuts | 快捷键 | 快捷鍵 | klogg | 快捷键 / 快捷鍵 |
| 481 | Show Whole File | 显示整个文件 | 顯示整個檔案 | new |  |
| 482 | Show colours | 显示颜色 | 顯示顏色 | new |  |
| 483 | Show marks | 显示标记 | 顯示標記 | new |  |
| 484 | Show marks and matches | 显示标记和匹配 | 顯示標記和符合項目 | new |  |
| 485 | Show matches | 显示匹配 | 顯示符合 | new |  |
| 486 | Show the number of recently opened files | 最近打开文件的显示数量 | 最近開啟檔案的顯示數量 | klogg, edited | 最近打开文件列表长度： / 最近開啟檔案列表長度： |
| 487 | Show the overview bar | 显示概览栏 | 顯示概覽欄 | new |  |
| 488 | Show whole file | 显示整个文件 | 顯示整個檔案 | new |  |
| 489 | Stop | 停止 | 停止 | klogg | 停止(&S) / 停止(&S) |
| 490 | Stop file loading | 停止加载文件 | 停止載入檔案 | klogg, edited | 停止正在加载的文件 / 停止檔案載入 |
| 491 | Stop the search | 停止搜索 | 停止搜尋 | new |  |
| 492 | Style | 主题 | 主題 | klogg | 主题 / 主題 |
| 493 | Subpixel | 子像素 | 子畫素 | new |  |
| 494 | Switch | 切换 | 切換 | new |  |
| 495 | Switch to File… | 切换到文件… | 切換到檔案… | klogg | 切换到文件 / 切換到檔案 |
| 496 | Switch to file | 切换到文件 | 切換到檔案 | klogg | 切换到文件 / 切換到檔案 |
| 497 | System | 系统 | 系統 | new |  |
| 498 | Tab 1 | 标签页 1 | 分頁 1 | new |  |
| 499 | Tab 2 | 标签页 2 | 分頁 2 | new |  |
| 500 | Tab 3 | 标签页 3 | 分頁 3 | new |  |
| 501 | Tab 4 | 标签页 4 | 分頁 4 | new |  |
| 502 | Tab 5 | 标签页 5 | 分頁 5 | new |  |
| 503 | Tab 6 | 标签页 6 | 分頁 6 | new |  |
| 504 | Tab 7 | 标签页 7 | 分頁 7 | new |  |
| 505 | Tab 8 | 标签页 8 | 分頁 8 | new |  |
| 506 | Tab name (empty for the file name) | 标签页名称（留空则使用文件名） | 分頁名稱（留空則使用檔名） | new |  |
| 507 | Tabs | 标签页 | 分頁 | new |  |
| 508 | Text Wrap | 自动换行 | 自動換行 | new |  |
| 509 | Text colour | 文本颜色 | 文字顏色 | new |  |
| 510 | Text or regular expression to colour | 要着色的文本或正则表达式 | 要著色的文字或正規表示式 | new |  |
| 511 | Text smoothing | 文本平滑 | 文字平滑 | new |  |
| 512 | Thai | 泰语 | 泰語 | new |  |
| 513 | The clipboard has no highlighter set to paste | 剪贴板中没有可粘贴的高亮规则集 | 剪貼簿中沒有可貼上的醒目提示規則集 | new |  |
| 514 | The clipboard has no highlighters to paste | 剪贴板中没有可粘贴的高亮规则 | 剪貼簿中沒有可貼上的醒目提示規則 | new |  |
| 515 | The clipboard holds no text | 剪贴板中没有文本 | 剪貼簿中沒有文字 | new |  |
| 516 | The open file can't be saved over itself. | 不能用已打开的文件覆盖其自身。 | 不能用已開啟的檔案覆蓋其自身。 | new |  |
| 517 | The options and shortcuts are always replaced. | 选项和快捷键总是会被替换。 | 選項和快捷鍵總是會被取代。 | new |  |
| 518 | The selection is {size}. At most {max} can be copied. | 选中内容为 {size}。最多可复制 {max}。 | 選取內容為 {size}。最多可複製 {max}。 | new |  |
| 519 | The selection is {size}. At most {max} can be sent to the scratchpad. | 选中内容为 {size}。最多可发送 {max} 到暂存器。 | 選取內容為 {size}。最多可傳送 {max} 到便條簿。 | new |  |
| 520 | The selection is {size}. Copy it to the clipboard? | 选中内容为 {size}。是否复制到剪贴板？ | 選取內容為 {size}。是否複製到剪貼簿？ | new |  |
| 521 | The system's default application | 系统默认应用 | 系統預設應用程式 | new |  |
| 522 | This tab is temporary: its notes are not saved. Export to keep them. | 此标签页是临时的：其笔记不会被保存。导出即可保留。 | 此分頁是臨時的：其筆記不會被儲存。匯出即可保留。 | new |  |
| 523 | Time (UTC) | 时间（UTC） | 時間（UTC） | new |  |
| 524 | To Base64 | 转为 Base64 | 轉為 Base64 | new |  |
| 525 | To Hex | 转为十六进制 | 轉為十六進位 | new |  |
| 526 | Toggle auto-refresh | 切换自动刷新 | 切換自動更新 | new |  |
| 527 | Toggle boolean combining | 切换布尔组合 | 切換布林組合 | new |  |
| 528 | Toggle case matching | 切换区分大小写 | 切換區分大小寫 | new |  |
| 529 | Toggle inverse matching | 切换反向匹配 | 切換反向符合 | new |  |
| 530 | Toggle keep search results | 切换保留搜索结果 | 切換保留搜尋結果 | new |  |
| 531 | Toggle regular expressions | 切换正则表达式 | 切換正規表示式 | new |  |
| 532 | Toggle text wrap | 切换自动换行 | 切換自動換行 | klogg / klogg, edited | 切换自动换行 / 切換文字換行 |
| 533 | Tools | 工具 | 工具 | klogg | 工具(&T) / 工具(&T) |
| 534 | Trace | 跟踪 | 追蹤 | new |  |
| 535 | Turkish | 土耳其语 | 土耳其語 | new |  |
| 536 | Turn on follow on scroll past the end | 滚动越过末尾时开启跟随 | 捲動越過末尾時開啟追蹤 | klogg, edited | 允许越界滚动 / 允許越界捲動 |
| 537 | Type the note; an empty note is dropped | 输入笔记；空笔记将被丢弃 | 輸入筆記；空筆記將被丟棄 | new |  |
| 538 | URL | URL | URL | new |  |
| 539 | URL to download | 要下载的 URL | 要下載的 URL | klogg, edited | 下载文件的URL: / 下載檔案的URL： |
| 540 | Unicode | Unicode | Unicode | new |  |
| 541 | Updates | 更新 | 檢查更新 | new |  |
| 542 | Use regex | 使用正则表达式 | 使用正規表示式 | klogg, edited | 使用正则匹配 / 使用正規表達式 |
| 543 | Use regex (Alt+5) | 使用正则表达式（Alt+5） | 使用正規表示式（Alt+5） | new |  |
| 544 | Use the system's change notifications | 使用系统的变更通知 | 使用系統的變更通知 | new |  |
| 545 | Variate colors | 颜色随机变化 | 顏色隨機變化 | klogg, edited | 透明度 / 變化顏色 |
| 546 | Vietnamese | 越南语 | 越南語 | new |  |
| 547 | View | 视图 | 檢視 | klogg | 视图 / 檢視 |
| 548 | Warning | 警告 | 警告 | new |  |
| 549 | Western European | 西欧语言 | 西歐語言 | new |  |
| 550 | Whole words | 全词匹配 | 全詞符合 | new |  |
| 551 | Wrap around | 循环查找 | 循環尋找 | new |  |
| 552 | Write a log file (from the next start) | 写入日志文件（下次启动起生效） | 寫入日誌檔案（下次啟動起生效） | new |  |
| 553 | Yes | 是 | 是 | new |  |
| 554 | You have version {version}. | 你的版本是 {version}。 | 你的版本是 {version}。 | new |  |
| 555 | You have version {version}.<br><br>{notes} | 你的版本是 {version}。<br><br>{notes} | 你的版本是 {version}。<br><br>{notes} | new |  |
| 556 | after | 之后 | 之後 | new |  |
| 557 | before | 之前 | 之前 | new |  |
| 558 | by ± | 幅度 ± | 幅度 ± | new |  |
| 559 | changed {count} h ago | {count} 小时前变更 | {count} 小時前變更 | new |  |
| 560 | changed {count} min ago | {count} 分钟前变更 | {count} 分鐘前變更 | new |  |
| 561 | changed {count} s ago | {count} 秒前变更 | {count} 秒前變更 | new |  |
| 562 | detected as {encoding} | 检测为 {encoding} | 偵測為 {encoding} | klogg, edited / klogg | 检测到编码: %1 / 偵測為 %1 |
| 563 | displayed as {encoding} | 显示为 {encoding} | 顯示為 {encoding} | klogg, edited / klogg | 转换至编码: %1 / 顯示為 %1 |
| 564 | e.g. **/nginx/*.log; /var/log/syslog* | 例如 **/nginx/*.log; /var/log/syslog* | 例如 **/nginx/*.log; /var/log/syslog* | new |  |
| 565 | from line {line} | 从第 {line} 行起 | 從第 {line} 行起 | new |  |
| 566 | from the next start | 下次启动起生效 | 下次啟動起生效 | new |  |
| 567 | klogg's options and shortcuts are not imported. | 不会导入 klogg 的选项和快捷键。 | 不會匯入 klogg 的選項和快捷鍵。 | new |  |
| 568 | klogg's settings, from: | klogg 的设置，来自： | klogg 的設定，來自： | new |  |
| 569 | kloggr closed unexpectedly | kloggr 意外关闭 | kloggr 意外關閉 | new |  |
| 570 | kloggr crashed | kloggr 崩溃了 | kloggr 崩潰了 | new |  |
| 571 | kloggr documentation | kloggr 文档 | kloggr 文件 | new |  |
| 572 | kloggr is the default application for this file | kloggr 是此文件的默认应用 | kloggr 是此檔案的預設應用程式 | new |  |
| 573 | kloggr {version} is available | kloggr {version} 已发布 | kloggr {version} 已推出 | new |  |
| 574 | kloggr — scratchpad | kloggr — 暂存器 | kloggr — 便條簿 | new |  |
| 575 | last {size} | 最后 {size} | 最後 {size} | new |  |
| 576 | no predefined filters in it | 其中没有预定过滤 | 其中沒有預定篩選 | new |  |
| 577 | or drop a file here | 或将文件拖放到此处 | 或將檔案拖放到此處 | new |  |
| 578 | part | 部分 | 部分 | new |  |
| 579 | showing from line {line} ({count} lines hidden) | 从第 {line} 行起显示（隐藏了 {count} 行） | 從第 {line} 行起顯示（隱藏了 {count} 行） | new |  |
| 580 | showing from {size} of {total} | 从 {size} 处起显示，共 {total} | 從 {size} 處起顯示，共 {total} | new |  |
| 581 | showing the last {size} of {total} | 显示最后 {size}，共 {total} | 顯示最後 {size}，共 {total} | new |  |
| 582 | the options and shortcuts | 选项和快捷键 | 選項和快捷鍵 | new |  |
| 583 | the part shown before no longer matches the file, showing the whole file | 之前显示的部分已与文件不符，现显示整个文件 | 之前顯示的部分已與檔案不符，現顯示整個檔案 | new |  |
| 584 | {count} highlighter set(s) | {count} 个高亮规则集 | {count} 個醒目提示規則集 | new |  |
| 585 | {count} lines hidden | 隐藏了 {count} 行 | 隱藏了 {count} 行 | new |  |
| 586 | {count} lines selected | 已选中 {count} 行 | 已選取 {count} 行 | new |  |
| 587 | {count} matches | {count} 个匹配 | {count} 個符合項目 | new |  |
| 588 | {count} predefined filter(s) | {count} 个预定过滤 | {count} 個預定篩選 | new |  |
| 589 | {count} search(es) of the history | {count} 条搜索历史 | {count} 條搜尋歷史 | new |  |
| 590 | {file} is empty | {file} 为空 | {file} 為空 | new |  |
| 591 | {file} — indexing {percent}% | {file} — 正在建立索引 {percent}% | {file} — 正在建立索引 {percent}% | new |  |
| 592 | {file} — indexing… | {file} — 正在建立索引… | {file} — 正在建立索引… | new |  |
| 593 | {file} — saving {percent}% | {file} — 正在保存 {percent}% | {file} — 正在儲存 {percent}% | new |  |
| 594 | {file} — {size}{modified} — {count} lines — {encoding} | {file} — {size}{modified} — {count} 行 — {encoding} | {file} — {size}{modified} — {count} 行 — {encoding} | new |  |
| 595 | {first}<br><br>The report is saved in {saved}.{others} Report issue opens a new GitHub issue with it, and copies it to the clipboard. | {first}<br><br>报告已保存在 {saved}。{others}“报告问题”会用它新建一个 GitHub issue，并将其复制到剪贴板。 | {first}<br><br>報告已儲存在 {saved}。{others}「回報問題」會用它建立一個 GitHub issue，並將其複製到剪貼簿。 | new |  |
| 596 | {font} (not installed) | {font}（未安装） | {font}（未安裝） | new |  |
| 597 | {key} is used by more than one action | {key} 被多个动作使用 | {key} 被多個動作使用 | new |  |
| 598 | {key}, or drop a file here | {key}，或将文件拖放到此处 | {key}，或將檔案拖放到此處 | new |  |
| 599 | {limit}+ of {limit}+ | {limit}+ / {limit}+ | {limit}+ / {limit}+ | new |  |
| 600 | {matches} found | 已找到 {matches} 个 | 已找到 {matches} 個 | new |  |
| 601 | {name} (1 file) | {name}（1 个文件） | {name}（1 個檔案） | new |  |
| 602 | {name} (by file name) | {name}（按文件名） | {name}（按檔名） | new |  |
| 603 | {name} (copy) | {name}（副本） | {name}（副本） | new |  |
| 604 | {name} ({count} files) | {name}（{count} 个文件） | {name}（{count} 個檔案） | new |  |
| 605 | {name}: "{value}" is not a number from {min} to {max} | {name}：“{value}”不是 {min} 到 {max} 之间的数字 | {name}：「{value}」不是 {min} 到 {max} 之間的數字 | new |  |
| 606 | {n} of {limit}+ | {n} / {limit}+ | {n} / {limit}+ | new |  |
| 607 | {n} of {total} | {n} / {total} | {n} / {total} | new |  |
| 608 | {n} of … ({percent} %) | {n} / …（{percent} %） | {n} / …（{percent} %） | new |  |
| 609 | {size} skipped | 已跳过 {size} | 已跳過 {size} | new |  |
| 610 | {text}<br><br>Log file: `{path}` | {text}<br><br>日志文件：`{path}` | {text}<br><br>日誌檔案：`{path}` | new |  |
| 611 | {total} found | 共找到 {total} 个 | 共找到 {total} 個 | new |  |
| 612 | {url} is not an http or https URL | {url} 不是 http 或 https URL | {url} 不是 http 或 https URL | new |  |
