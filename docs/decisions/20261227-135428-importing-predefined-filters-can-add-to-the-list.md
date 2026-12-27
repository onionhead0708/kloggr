# Importing predefined filters can add to the list

**klogg:** Import replaces all predefined filters (klogg issue #539).

**kloggr:** when the list isn't empty, Import asks whether to add the imported filters to it or to replace it. Adding skips filters whose pattern and regex flag are already in the list, whatever their name. The dialog's OK still has to keep the result.

**Why:** importing a colleague's filters shouldn't drop your own.

**Code:** `FiltersEditor::import_file`, `ImportMode`.
