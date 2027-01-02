import Export
open Lean

def main (args : List String) : IO Unit := do
  let report :: modules := args | throw <| IO.userError "arguments"
  unless !modules.isEmpty && modules.eraseDups == modules do throw <| IO.userError "modules"
  initSearchPath (← findSysroot)
  let targets := modules.toArray.map String.toName
  let env ← importModules (targets.map fun n => { module := n }) {}
  let mut names := #[]
  for (n, c) in env.constants do
    unless c.isTheorem do continue
    let some idx := env.getModuleIdxFor? n | throw <| IO.userError "origin"
    let m := env.header.moduleNames[idx.toNat]!
    if targets.contains m then names := names.push (m, n)
  let sorted := names.qsort (fun a b => Name.quickLt a.2 b.2)
  let mut roots := #[]
  for (m, n) in sorted do
    let s := Name.toStringWithSep "." true n
    unless s.toName == n do throw <| IO.userError s!"name {n}"
    roots := roots.push (m.toString, s)
  M.run env do
    initState env
    dumpMetadata
    for (_, n) in sorted do dumpConstant n
    let seen := (← get).visitedConstants
    for (_, n) in sorted do
      unless seen.contains n do throw <| IO.userError s!"omitted {n}"
    let json := Json.mkObj [("roots", toJson roots), ("modules", toJson modules),
      ("declarations", toJson seen.size)]
    IO.FS.writeFile report (json.compress ++ "\n")
