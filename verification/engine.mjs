import {readFileSync} from "node:fs"
import assert from "node:assert/strict"
const programs=JSON.parse(readFileSync(0, "utf8"))
let count=0
for(const [code, trials] of programs){
    const m=new WebAssembly.Module(Buffer.from(code, "hex"))
    assert.equal(WebAssembly.Module.imports(m).length,0)
    assert.equal(WebAssembly.Module.customSections(m,"0").length,1)
    const w=new WebAssembly.Instance(m).exports
    for(const [inputs,outputs] of trials){
        const args=inputs.map(BigInt)
        const values=w[0](...args).map(v=>BigInt.asUintN(64,v))
        assert.deepEqual(values,outputs.map(BigInt))
        if(w.check){
            const data=new DataView(w.memory.buffer)
            args.forEach((n,i)=>data.setBigUint64(i*8,n,true))
            assert.equal(w.check(0,args.length*8),Number(values[1]))
            assert.equal(w.check(0,args.length*8+1),0)
        }
        if(w.run){
            if(values[0]===0n)assert.equal(BigInt.asUintN(64,w.run(args[0])),values[1])
            else assert.throws(()=>w.run(args[0]),WebAssembly.RuntimeError)
        }
        count++
    }
}
process.stdout.write(JSON.stringify([programs.length,count]))
