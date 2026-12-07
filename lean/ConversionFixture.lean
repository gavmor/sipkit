import SipkitProofs.Conversion

open SipkitProofs

/-- Render a rational as a JSON number. The fixture's quantiles are
integers by construction (integer trials); anything else is a loud
failure, not a silent rounding. -/
def ratToJson (q : ℚ) : String :=
  if _ : q.den = 1 then toString q.num
  else panic! "non-integer quantile in fixture"

/-- Generate the empirical-quantile fixture: the nearest-rank
quantiles of `[3, 1, 4, 1, 5, 9, 2, 6]` at y = 0.10 / 0.25 / 0.50 /
0.75 / 0.90, computed by Lean's `empiricalQuantile`.
Usage: `lake exe conversion-fixture [output-path]` (default
`../fixtures/conversion-empirical-quantiles.json`, relative to
`lean/`). -/
def main (args : List String) : IO UInt32 := do
  let out := args.head?.getD "../fixtures/conversion-empirical-quantiles.json"
  let trials : List ℚ := [3, 1, 4, 1, 5, 9, 2, 6]
  let ys : List (String × ℚ) :=
    [("0.10", 1/10), ("0.25", 1/4), ("0.50", 1/2), ("0.75", 3/4), ("0.90", 9/10)]
  let cases : List String := ys.map fun (s, y) =>
    "{\"y\":" ++ s ++ ",\"q\":" ++ ratToJson (empiricalQuantile trials y) ++ "}"
  let json :=
    "{\n" ++
    "\"source\":\"Lean (SipkitProofs.Conversion), nearest-rank empirical quantiles of [3, 1, 4, 1, 5, 9, 2, 6]\",\n" ++
    "\"trials\":[3, 1, 4, 1, 5, 9, 2, 6],\n" ++
    "\"cases\":[" ++ String.intercalate ",\n" cases ++ "]\n}\n"
  IO.FS.writeFile out json
  IO.println ("wrote " ++ out)
  return 0
