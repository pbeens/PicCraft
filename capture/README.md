# What we found in C:\Program Files (x86)\Google\Picasa3\Picasa3.exe

Picasa3.exe is a program for Windows, built for x86 (32-bit). Its internal names were removed (stripped), so most functions will have generated names.

Evidence ev_a7aaf021772e3c22a488b8a79ca2bd35eb0bfd918c0e4166d9e2c164d16975fd.

```json
{
  "architecture": "x86",
  "bits": 32,
  "dotnet_arch": null,
  "entry_point": "0xbef35e",
  "format": "pe",
  "format_name": "PE (Windows)",
  "kind": "executable",
  "libraries": [
    "ADVAPI32.dll",
    "AVIFIL32.dll",
    "COMCTL32.dll",
    "COMDLG32.dll",
    "DDRAW.dll",
    "GDI32.dll",
    "IMM32.dll",
    "IPHLPAPI.DLL",
    "KERNEL32.dll",
    "MPR.dll",
    "MSVFW32.dll",
    "OLEAUT32.dll",
    "SHELL32.dll",
    "SHLWAPI.dll",
    "USER32.dll",
    "VERSION.dll",
    "WININET.dll",
    "WINMM.dll",
    "WINSPOOL.DRV",
    "WINTRUST.dll",
    "WS2_32.dll",
    "mscms.dll",
    "ole32.dll",
    "urlmon.dll"
  ],
  "next_steps": [
    {
      "tool": "core_overview_show",
      "why": "a one-page summary: sections, imports, counts"
    },
    {
      "tool": "native_functions_list",
      "why": "every function we found"
    },
    {
      "tool": "native_strings_find",
      "why": "find text the program shows or uses"
    },
    {
      "tool": "native_function_study",
      "why": "a full dossier on one function (start with main or the entry point)"
    },
    {
      "tool": "core_feature_find",
      "why": "follow a word you see in the app to the code behind it"
    },
    {
      "tool": "native_pe_resources_list",
      "why": "icons, version information and the manifest"
    }
  ],
  "operating_system": "Windows",
  "plain_english": "Picasa3.exe is a program for Windows, built for x86 (32-bit). Its internal names were removed (stripped), so most functions will have generated names.",
  "recommended_toolsets": [
    "core",
    "native",
    "formats"
  ],
  "stripped": true,
  "symbol_table_stripped": true,
  "toolchain_hints": [
    {
      "category": "compiler",
      "evidence": "Rich header",
      "id": "msvc",
      "label": "Microsoft Visual C++ toolchain",
      "strength": "strong"
    }
  ]
}
```

## Ghidra

Deep mode: Ghidra has analysed C:\Program Files (x86)\Google\Picasa3\Picasa3.exe (4 min), so decompiling it is quick.
