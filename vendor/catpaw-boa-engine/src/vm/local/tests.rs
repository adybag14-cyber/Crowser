use crate::{Context, Source};

fn check(body: &str) {
    let src = format!("(()=>{{{body}}})()");
    let value = Context::default().eval(Source::from_bytes(&src)).unwrap();
    assert_eq!(value.as_boolean(), Some(true), "{body}");
}

#[test]
fn reductions_preserve_loop_state_and_number_rounding() {
    check(
        r#"
        let s = 0, i;
        for (i = -200; i < 100000; ++i) s += i;
        if (i !== 100000 || s !== 4999929900) return false;
        let t = 10;
        for (i = 1000; i > -20; i--) t += i;
        if (i !== -20 || t !== 500320) return false;
        let x = 9007199254740990;
        for (let j = 0; j < 1000; ++j) x += 1;
        let f = 0, ref = 0;
        for (let j = 0; j < 10000; j++) f += .1;
        for (let j = 0; j < 10000; j++) ref = Number(ref) + .1;
        return x === 9007199254740992 && f === ref;
    "#,
    );
    check(
        r#"
        const a = [7, 11], o = { x: 3, y: 5 };
        let sum = 0;
        for (let i = 0; i < 20000; ++i) sum += a[1] * o.x - a[0] + o.y;
        let v = 1;
        for (let i = 0; i < 10; ++i) v += v;
        return sum === 620000 && v === 1024;
    "#,
    );
}

#[test]
fn loads_with_observable_effects_are_never_hoisted() {
    check(
        r#"
        let calls = 0;
        const o = { get x(){return ++calls} };
        const a = [1,,3];
        Object.setPrototypeOf(a, {get 1(){return ++calls}});
        const p = new Proxy({x: 1}, {get(){return ++calls}});
        let s = 0;
        for (let i = 0; i < 2000; ++i) s += o.x + a[1] + p.x;
        const m = {valueOf(){return ++calls}};
        for (let i = 0; i < 2000; ++i) s += m;
        return calls === 8000 && s === 32004000;
    "#,
    );
}

#[test]
fn reductions_respect_iteration_limits_and_interrupts() {
    let src = Source::from_bytes("(()=>{let s=0;for(let i=0;i<100000;i++)s+=i;return s})()");
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(1234);
    assert!(ctx.eval(src).is_err());
    let mut ctx = Context::default();
    ctx.set_deadline(Some(
        std::time::Instant::now() + std::time::Duration::from_secs(60),
    ));
    // Request a stop after the first deadline check, while fuel remains.
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    ctx.replace_host_interrupt(Some(stop.clone()));
    ctx.eval(Source::from_bytes("0")).unwrap();
    stop.store(true, std::sync::atomic::Ordering::Release);
    assert!(
        ctx.eval(Source::from_bytes(
            "(()=>{let s=0;for(let i=0;i<100000;i++)s+=i;return s})()"
        ))
        .is_err()
    );
}

#[test]
fn calls_keep_this_arguments_scopes_and_exception_handlers() {
    check(
        r#"
        let n = 0;
        function add(a,b=3) { n += a+b; return n; }
        function strict(v){ 'use strict'; return [this,v,arguments.length]; }
        function outer(i) { if(i===123) throw i; return add(i); }
        function sloppy(){return this}
        for (let i=0; i<500; ++i) {
          try {outer(i)} catch(e) { if(e!==123) return false; }
          const t = strict(i, 5);
          if (t[0]!==undefined || t[1]!==i || t[2]!==2 || sloppy()!==globalThis) return false;
        }
        return n===126124;
    "#,
    );
}

#[test]
fn record_spread_copies_only_own_enumerable_properties() {
    check(
        r#"
        const k=Symbol(), inner={}, o={first:1,[k]:inner,last:2};
        const b={...o}; b.first=7;
        if (o.first!==1 || b[k]!==inner || Reflect.ownKeys(b)[2]!==k) return false;
        let calls=0;
        const src={get a(){calls++; delete this.b; return 3},b:2,4:'idx'};
        Object.defineProperty(src,'x',{value:11});
        const out={...src};
        const {a,...rest}=out;
        const other={...Object.assign(Object.create(null),{q:6})};
        return calls===1 && a===3 && !('a' in rest) && rest[4]==='idx' &&
            !('x' in out) && !('b' in out) && Object.getPrototypeOf(other)===Object.prototype;
    "#,
    );
}

#[test]
fn array_bulk_copy_observes_species_holes_and_spreadability() {
    check(
        r#"
        const obj = {}, a = [obj, -0, 3.5, 7];
        const b = a.slice(1).concat(a.slice(0,1));
        if (!Object.is(b[0],-0) || b[3]!==obj || b.length!==4) return false;
        const sparse = [1,,3];
        if (1 in sparse.slice() || 2 in [1].concat(sparse)) return false;
        let gets=0;
        const proto=Object.create(Array.prototype,{1:{get(){gets++;return 44}}});
        Object.setPrototypeOf(sparse,proto);
        if(sparse.slice()[1]!==44 || gets!==1) return false;
        const second = [8,9];
        Object.defineProperty(second, Symbol.isConcatSpreadable, {get(){second[0]=5;return true}});
        if([3,4].concat(second).join()!=='3,4,5,9') return false;
        let defs=0;
        a.constructor = {[Symbol.species]:function(){
            return new Proxy({}, {defineProperty(o,k,d){defs++;return Reflect.defineProperty(o,k,d)}})
        }};
        return a.slice(1,3).length===2 && defs===3;
    "#,
    );
}

#[test]
fn integer_callbacks_preserve_order_and_bail_out_before_overflow() {
    check(
        r#"
        const sub = (a,b) => a-b, plus = (a,b) => a+b;
        const mult = (a,b) => a*b;
        let s=123, x=2147483500, t=0;
        for (let i=1; i<5000; i++) s=sub(s,i);
        for (let i=0; i<2000; i++) x=plus(x,i&15);
        for (let i=-1; i>-5000; i--) t=plus(t,i|1);
        let n=1;
        for (let i=0; i<33; i++) n=mult(n,i);
        return s===-12497377 && x===2147498500 && t===-12495001 && n===0;
    "#,
    );
    check(
        r#"
        let calls=0;
        const f = (a,b) => {calls++; return a+b};
        let sum=0;
        for(let j=0;j<1000;++j) sum=f(sum,j&7);
        return sum===3500 && calls===1000;
    "#,
    );
}

#[test]
fn numeric_literals_preserve_width_and_following_instructions() {
    check(
        r#"
        const a = Array.from({length: 257}, (_, i) => i);
        let s = 0;
        for (let i = 0; i < 2570; ++i) s += a[i % 257];
        const values = [-32768, 65535, -2147483648, 2147483647, 1.25, 1.1, -0];
        return s === 328960 && values.join() === '-32768,65535,-2147483648,2147483647,1.25,1.1,0'
            && Object.is(values[6], -0);
    "#,
    );
}

#[test]
fn computed_properties_and_missing_paths_observe_mutations() {
    check(
        r#"
        const o = {x: 5, 0: 10};
        function read(o, k) { return [o[k], o.missing, o.hasOwnProperty(k)]; }
        for (let i=0; i<100; ++i) {
            const a = read(o, "x");
            if (a[0]!==5 || a[1]!==undefined || !a[2]) return false;
        }
        let hits=0;
        const parent = Object.getPrototypeOf(o);
        try {
            Object.defineProperty(parent, "missing", {configurable:true,get(){return ++hits}});
            Object.defineProperty(o,"x",{get(){return ++hits}});
            if (read(o,"x").join()!=="1,2,true") return false;
            delete o.x;
            if (read(o,"0").join()!=="10,3,true") return false;
            o.hasOwnProperty = () => 17;
            return read(o,"x").join()===",4,17";
        } finally { delete parent.missing; }
    "#,
    );
}

#[test]
fn scoped_calls_keep_fresh_bindings_and_mapped_arguments() {
    check(
        r#"
        function make(x) {
            var y = x;
            const save = () => [x, y, this.n];
            arguments[0] += 2;
            y += 3;
            return save;
        }
        const fns=[];
        for (let i=0; i<256; i++) fns.push(make.call({n:i}, i));
        for (let i=0; i<256; i++) if (fns[i]().join()!==[i+2,i+3,i].join()) return false;
        let total=0;
        function outer(i) {
            function add(x) { total += x; }
            if (i === 5) throw () => add(i);
            return () => add(i);
        }
        for (let i=0; i<256; i++) {
            try { outer(i)(); } catch (e) { e(); }
        }
        return total === 32640;
    "#,
    );
}

#[test]
fn forwarding_trap_rechecks_descriptor_identity_and_revocation() {
    check(
        r#"
        const target={x:1}, handler={get(t,k){return t[k]}};
        const pair=Proxy.revocable(target,handler);
        function get(p){return p.x}
        for(let i=0;i<200;i++){target.x=i;if(get(pair.proxy)!==i)return false}
        let hits=0;
        Object.defineProperty(target,"x",{get(){return ++hits},configurable:true});
        if(get(pair.proxy)!==1 || hits!==1) return false;
        Object.defineProperty(target,"x",{value:-0,configurable:false,writable:false});
        if(!Object.is(get(pair.proxy),-0)) return false;
        handler.get=()=>0;
        try {get(pair.proxy);return false} catch (e) { if(!(e instanceof TypeError)) return false; }
        Object.defineProperty(handler,"get",{get(){hits++;return (t,k)=>t[k]}});
        if(!Object.is(get(pair.proxy),-0) || hits!==2) return false;
        pair.revoke();
        try {get(pair.proxy);return false} catch(e){return e instanceof TypeError}
    "#,
    );
}

#[test]
fn dense_maps_promote_without_changing_live_iterator_positions() {
    check(
        r#"
        let m=new Map();
        for(let i=0;i<10000;i++)m.set(i,{i});
        m.set(-0,8);
        if(m.get(0)!==8 || m.has("1") || m.has(2.1) || m.size!==10000)return false;
        const it=m.keys();
        if(it.next().value!==0)return false;
        m.delete(1);
        m.set(1,11);
        m.set("x",3);
        if(it.next().value!==2 || m.get(1)!==11 || [...m.keys()].slice(-2).join()!=="1,x")return false;
        m.clear();
        m.set(0,4);
        if (it.next().value!==0 || !it.next().done) return false;
        const n=new Map([[0,1],[1,2],[2,3]]), log=[];
        n.forEach((v,k)=>{log.push(k); if(k===0){n.clear();n.set(6,8)}});
        return log.join()==="0,6" && m.size===1 && n.size===1;
    "#,
    );
}

#[test]
fn numeric_sort_checks_shape_changes_and_falsy_differences() {
    check(
        r#"
        const rows=Array.from({length:1000},(_,i)=>i%2 ? {k:i%4,i} : {i,k:i%4});
        rows.sort((a,b)=>a.k-b.k||b.i-a.i);
        if(!rows.every((x,j)=>x.i===(j>>0)%250*(-4)+996+Math.floor(j/250)))return false;
        for(const k of [NaN,Infinity,-Infinity,0,-0]) {
            const a=Array.from({length:68},(_,i)=>({k,i}));
            a.sort((l,r)=>l.k-r.k||r.i-l.i);
            if(!a.every((x,j)=>x.i===67-j))return false;
        }
        let reads=0;
        Object.defineProperty(rows[500],"k",{get(){reads++;return -1}});
        rows.sort((a,b)=>a.k-b.k);
        return reads>0 && rows[0].k===-1;
    "#,
    );
}

#[test]
fn record_values_survive_storage_growth_and_integer_string_joins() {
    check(
        r#"
        const data=[];
        for(const n of [-2147483648,-1,0,1,2147483647]) {
            for(const text of ["","é","a\u0000", "€", "𐍈", "z".repeat(50)]) {
                const obj={n,text,label:text+n,rev:n+text};
                obj.extra={n};
                data.push(obj);
            }
        }
        return data.every(o=>o.label===o.text.concat(String(o.n)) &&
            o.rev===String(o.n).concat(o.text) && o.extra.n===o.n);
    "#,
    );
}

#[test]
fn append_records_preserves_induction_and_temporaries() {
    check(
        r#"
        const rows=[];
        let i;
        for(i=-15000;i<15000;++i) rows.push({i, label:"row"+i, n:i%13, ok:i%11===0});
        if(i!==15000 || rows.length!==30000) return false;
        for(let j=0;j<rows.length;++j) {
            const r=rows[j], x=j-15000;
            if(r.i!==x || r.label!=="row".concat(x) ||
                !Object.is(r.n,x%13) || r.ok!==(x%11===0)) return false;
        }
        const rev=[];
        for(i=400;i>-400;--i) rev.push({i, neg:i*(-1), rows});
        return i===-400 && rev.length===800 && rev[12].i===388 &&
            rev[1].rows===rows && Object.is(rev[400].neg,-0);
    "#,
    );
}

#[test]
fn append_records_bails_before_observable_operations() {
    check(
        r#"
        function fill(a, n) {
            for(let i=0;i<150;i++) a.push({i, n:i+n});
        }
        const a=[];
        fill(a,1);
        let calls=0;
        a.push=function(r){calls+=r.n};
        fill(a,0);
        if(calls!==11175 || a.length!==150) return false;
        const b=[];
        let reads=0;
        fill(b,{valueOf(){return ++reads}});
        if(reads!==150 || b[149].n!==299) return false;
        let seen=0;
        const c=[];
        const oldLength=Array.prototype.length;
        try {
            Object.defineProperty(Array.prototype,"88",{
                configurable:true, set(v){seen+=v.i}
            });
            fill(c,1);
        } finally {
            delete Array.prototype[88];
            Array.prototype.length=oldLength;
        }
        if(seen!==88 || c.length!==150 || 88 in c) return false;
        Object.defineProperty(b,"length",{writable:false});
        try { fill(b,2); } catch(e) { return e instanceof TypeError && b.length===150; }
        return false;
    "#,
    );
}

#[test]
fn field_filter_checks_accessors_holes_and_species() {
    check(
        r#"
        const rows=[];
        for(let i=0;i<300;i++) rows.push(i%2 ? {i,keep:i%3} : {keep:i%3,i});
        const choose=r=>r.keep;
        const result=rows.filter(choose);
        if(result.length!==200 || result[1]!==rows[2] || result[199]!==rows[299]) return false;
        let reads=0;
        Object.defineProperty(rows[190],"keep",{get(){
            reads++;
            delete rows[191];
            return true;
        }});
        if(rows.filter(choose).length!==199 || reads!==1) return false;
        const saved=[];
        rows.constructor={ [Symbol.species]:function(){return saved} };
        if(rows.filter(choose)!==saved || saved.length!==199 || reads!==2) return false;
        const other=Array.from({length:64},()=>({keep:true}));
        Object.defineProperty(other,"constructor",{get(){other.length=50; return Array}});
        return other.filter(choose).length===50;
    "#,
    );
}

#[test]
fn record_append_obeys_iteration_limit() {
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(1234);
    let src = Source::from_bytes("(()=>{ const a=[]; for(let i=0;i<10000;i++) a.push({i}); })()");
    assert!(ctx.eval(src).is_err());
}

#[test]
fn enumeration_resumes_after_shape_and_prototype_changes() {
    check(
        r#"
        const sym=Symbol();
        const proto={hidden:1, inherited:2, first:3};
        const o={first:0,hidden:1,[sym]:2,other:3,last:4};
        Object.defineProperty(o,"hidden",{enumerable:false});
        const out=[];
        for(const key in o) {
            out.push(key);
            if(key==="first") {
                delete o.other;
                o.later=1;
                Object.setPrototypeOf(o,proto);
            }
        }
        if(out.join()!=="first,last,inherited") return false;
        const symKeys=[];
        for(const k in {a:1,[sym]:1,b:2}) symKeys.push(k);
        if(symKeys.join()!=="a,b") return false;
        const obj={a:1,b:2,c:3};
        function* keys(x){for(const key in x) yield key}
        const it=keys(obj);
        if(it.next().value!=="a") return false;
        delete obj.b;
        return it.next().value==="c" && it.next().done;
    "#,
    );
}
