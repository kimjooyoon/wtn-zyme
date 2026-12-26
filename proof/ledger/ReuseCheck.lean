import Reuse
import Lean.Data.Json

open Lean Book.Reuse

def fit (input : Json) : Option Json := do
  let v ← (fromJson? (α := List (List Nat)) input).toOption
  let [k,b] :: items := v | none
  guard (0 < k && k ≤ 8 && 0 < b && b ≤ 1048576 && 0 < items.length && items.length ≤ 8)
  let rows ← items.reverse.mapM fun item => do
    let [g,w] := item | none
    guard (g ≤ 1000000000 && w ≤ 1048576)
    pure (Row.mk g w)
  let p := best rows k b
  return toJson [p.mask,p.gain,p.size]

def main : IO Unit := do
  let input ← IO.getStdin
  let output ← IO.getStdout
  repeat
    let s ← input.getLine
    if s.isEmpty then break
    let some result := (Json.parse s).toOption.bind fit | throw (IO.userError "610")
    output.putStrLn result.compress
    output.flush
