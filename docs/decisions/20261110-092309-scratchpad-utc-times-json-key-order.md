# Scratchpad: UTC times, JSON key order

**klogg:** the scratchpad shows a Unix time in a time zone picked from a list, and "Format json" sorts the object keys (`QJsonObject` keeps them sorted). A tab of instructions ("You can add tabs by pressing +") comes first.

**kloggr:** times (Unix seconds and Windows FILETIME) are shown in UTC only, "Format json" keeps the keys in their order, and there is no instructions tab (the `+` button has a tooltip, and Ctrl+N works as in klogg). The scratchpad is its own window, as in klogg, and closes with the app.

**Why:** time zone data would need another dependency, and UTC is how logs are usually compared. Keeping the key order shows the JSON as it was logged.

**Code:** `kloggr_core::scratch`, `crate::scratchpad`.
