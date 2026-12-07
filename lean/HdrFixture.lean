import SipkitProofs.Hdr

open SipkitProofs

/-- Generate the HDR 2.0 Lean-reference fixture: the values of
`SipkitProofs.Hdr.hdrUniformDecimal` for the spreadsheet golden's seeds
(entity 1, varId 2, seed3 3, seed4 4) and counters 1..10000, in the same
JSON shape as `fixtures/hdr-2.0-seed-standard.json`.
Usage: `lake exe hdr-fixture [output-path]` (default
`../fixtures/hdr-2.0-lean.json`, relative to `lean/`). -/
def main (args : List String) : IO UInt32 := do
  let out := args.head?.getD "../fixtures/hdr-2.0-lean.json"
  let cases : List String :=
    (List.range 10000).map fun c =>
      let counter := c + 1
      "{\"counter\":" ++ toString counter ++ ",\"u\":"
        ++ hdrUniformDecimal counter 2 1 3 4 ++ "}"
  let json :=
    "{\n" ++
    "\"source\":\"Lean reference (SipkitProofs.Hdr), seeds entity 1 / varId 2 / seed3 3 / seed4 4\",\n" ++
    "\"seeds\":{\"entity\":1,\"varId\":2,\"seed3\":3,\"seed4\":4},\n" ++
    "\"cases\":[" ++ String.intercalate ",\n" cases ++ "]\n}\n"
  IO.FS.writeFile out json
  IO.println ("wrote " ++ out ++ " (10000 cases)")
  return 0
