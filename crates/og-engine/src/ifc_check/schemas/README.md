# The IFC schemas

The EXPRESS schemas that IFC files are checked against, as they are, unchanged:

| File | Version | From |
|---|---|---|
| `IFC2X3_TC1.exp` | IFC2X3 TC1 | buildingSMART, [IFC4.3.x-development/reference_schemas](https://github.com/buildingSMART/IFC4.3.x-development/tree/master/reference_schemas) |
| `IFC4_ADD2_TC1.exp` | IFC4 ADD2 TC1 | buildingSMART, the same place |
| `IFC4X3_ADD2.exp` | IFC4.3 ADD2 (ISO 16739-1:2024) | as published by buildingSMART, from [web-ifc](https://github.com/ThatOpen/engine_web-ifc/tree/main/src/schema-generator) |

The schemas are © buildingSMART International. Ographis reads them as they are, when it checks
a file: nothing is generated from them into the code.

`tools/compare_ifc_checks.py` compares the check with that of ifcopenshell on files broken on
purpose, and runs on every push.
