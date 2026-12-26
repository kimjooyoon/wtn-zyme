import ReuseIndex
import Lean.Data.Json

open Lean Book.Reuse

def sweep (n : Nat) (v : List (List Nat)) : Option Json := do
  guard (0 < n && n ≤ 8 && n < v.length && v.length ≤ n+4096)
  let rows ← (v.take n).reverse.mapM fun item => do
    let [g,w] := item | none
    guard (g ≤ 1000000000 && w ≤ 777)
    pure (Row.mk g w)
  let table := Book.Reuse.index rows
  let out ← (v.drop n).mapM fun terms => do
    let [u,m,k,b] := terms | none
    guard (u ≤ 256000000000 && m ≤ 32768000000000 && 0 < k && k ≤ 8 && 0 < b && b ≤ 1048576)
    let p := lookup table u k b
    let t := best (price u rows) k b
    guard (p.mask == t.mask && p.gain == t.gain && p.size == t.size)
    pure [p.mask,p.gain,p.size,if p.mask == 0 then 0 else if p.gain < m then 1 else 2]
  return toJson out

def fit (input : Json) : Option Json := do
  let v ← (fromJson? (α := List (List Nat)) input).toOption
  if let [4,n,1] :: req := v then
    return ← sweep n req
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
