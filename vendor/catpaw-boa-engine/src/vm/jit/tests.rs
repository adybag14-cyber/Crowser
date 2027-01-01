use super::{ENABLED, STATS, Stats, memory::MAPPED};
use crate::{Context, JsValue, NativeFunction, Source, js_string};

fn evaluate(source: &str, native: bool) -> String {
    ENABLED.set(native);
    STATS.set(Some(Stats::default()));
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_recursion_limit(72);
    ctx.register_global_builtin_callable(
        js_string!("collect"),
        0,
        NativeFunction::from_fn_ptr(|_, _, _| {
            boa_gc::force_collect();
            Ok(JsValue::undefined())
        }),
    )
    .unwrap();
    let result = ctx
        .eval(Source::from_bytes(source))
        .unwrap()
        .to_string(&mut ctx)
        .unwrap()
        .to_std_string_escaped();
    if native {
        let stats = STATS.get().unwrap();
        assert!(stats.compiled > 0 && stats.hits > 0 && stats.steps > 50);
    }
    STATS.set(None);
    drop(ctx);
    boa_gc::force_collect();
    assert_eq!(MAPPED.get(), 0);
    result
}

fn differential(body: &str) {
    let src = format!("(()=>{{{body}}})()");
    let reference = evaluate(&src, false);
    assert_eq!(evaluate(&src, true), reference);
}

#[test]
fn integer_overflow_float_nan_and_negative_zero() {
    differential(
        r#"
    function calc(a,b){
        const m=a*b, d=a/b, r=a%b;
        let n=a; ++n; --n;
        return [a+b,a-b,m,d,r,1/m,1/r,1/(-a),n,a<<b,a>>b,a>>>b,a|b,a&b,a^b,
            a<b,a>b,a<=b,a>=b,a==b,a===b,a!=b,a!==b,!a,typeof a].join(',');
    }
    let result='';
    for (let i=0;i<100;i++) result+=calc(i,i-4);
    for(const a of [0,-0,1,-1,2147483647,-2147483648,3.5,-1.5,NaN,Infinity,-Infinity,1e300])
        for(const b of [0,-0,-1,2,NaN,Infinity]) result+=calc(a,b);
    return result;
    "#,
    );
}

#[test]
fn named_indexed_and_proxy_guards() {
    differential(
        r#"
    let log=[],o={x:1},a=[1,2,3],p={x:17};
    function read(o,a,k){o.x=o.x+1; a[k]=a[k]+2; return o.x+a[k]}
    for(let i=0;i<150;i++){
        if(i===35)o.y=4;
        if(i===50){delete o.x;Object.setPrototypeOf(o,p);delete a[1];Object.setPrototypeOf(a,{1:9});}
        if(i===60)Object.defineProperty(o,'x',{configurable:true,get(){log.push('g');return 12},set(v){log.push(v)}});
        if(i===85)o=new Proxy(o,{get(t,k){log.push(k);return 22},set(){log.push('s');return true}});
        if(i===94) a[100000]=4;
        log.push(read(o,a,i===95?100000:i%3));
    }
    return log.join();
    "#,
    );
}

#[test]
fn frame_transfers_gc_and_exceptions() {
    differential(
        r#"
    let count=0,seen=[];
    function f(x,depth){
        count+=x;
        const box={x,count};
        if(depth) return f(x,depth-1)+box.count;
        if(x===70) throw new TypeError('inside');
        if(x%19===0) collect();
        return box.count;
    }
    for(let i=0;i<140;i++){
        try{seen.push(f(i,i===90?120:2))}catch(e){seen.push(e.name)}
    }
    return seen.join()+count;
    "#,
    );
}

#[test]
fn deferred_prototypes_are_real_mutable_data_properties() {
    differential(
        r#"
    let base=Object.getOwnPropertyDescriptor(globalThis,'Date'),saved=base.value;
    delete globalThis.Date;
    const s=Object.getPrototypeOf('a');
    s.extra=23;
    const ctor=s.constructor;
    let sum=0;
    function append(i){let value=Math.abs(-i);return value+'a'.extra}
    for(let i=0;i<100;i++)sum+=append(i);
    const view=new Uint16Array(3);
    collect();
    return [base.get,base.writable,base.configurable,new saved(0).getTime(),sum,
            ctor===String,ctor.prototype===s,view.byteLength,Math.max(1,3)].join();
    "#,
    );
}

#[test]
fn poll_and_iteration_limits_survive_native_backedges() {
    ENABLED.set(true);
    let mut ctx = Context::default();
    ctx.runtime_limits_mut().set_loop_iteration_limit(120);
    let program =
        "function f(x){let n=0; while(x>0){n+=x;--x}return n} for(let i=0;i<80;i++)f(12);";
    ctx.eval(Source::from_bytes(program)).unwrap();
    assert!(MAPPED.get() > 0);
    assert!(ctx.eval(Source::from_bytes("f(1000)")).is_err());
    ctx.set_deadline(Some(
        std::time::Instant::now() + std::time::Duration::from_secs(10),
    ));
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(true));
    ctx.replace_host_interrupt(Some(stop));
    ctx.runtime_limits_mut().set_loop_iteration_limit(u64::MAX);
    assert!(ctx.eval(Source::from_bytes("f(1000000)")).is_err());
}

#[test]
fn repeated_context_teardown_releases_code_and_heap() {
    for _ in 0..24 {
        let mut ctx = Context::default();
        ctx.eval(Source::from_bytes(
            "function f(i){let a={x:i};a.x++;return a} for(let i=0;i<1000;i++)f(i)",
        ))
        .unwrap();
        assert!(MAPPED.get() > 0);
        drop(ctx);
        boa_gc::force_collect();
        assert_eq!(MAPPED.get(), 0);
        assert_eq!(boa_gc::managed_heap_bytes(), (0, 0));
    }
}

#[test]
fn guarded_factories_and_lexicographic_integer_keys() {
    differential(
        r#"
    function make(x){return {x, key:x%31, active:x%3!==0}}
    function project(f){
        return function run(n,offset){
            const items=[];
            for(let i=0;i<n;i++)items.push(f(i+offset));
            items.sort((a,b)=>a.key-b.key||b.x-a.x);
            for(let j=1;j<items.length;j++){
                const a=items[j-1],b=items[j];
                if(a.key>b.key||a.key===b.key&&a.x<b.x)throw Error("order");
            }
            return items.map(o=>o.x).join();
        }
    }
    let a=project(make)(2000,-974);
    let effects=0;
    let b=project(x=>{effects++;return {x,key:x%3.5}})(1024,500);
    function records(f,n,offset){
        const out=[];
        for(let i=0;i<n;i++)out.push(f(i+offset));
        return out
    }
    const ints=x=>({x, value:(x+7)*3, active:x%3!==1, rem:x%17});
    for(const start of [-2341, 13, 715827000, 2147482647, 0.25]) {
        const rows=records(ints,2048,start);
        for(let k=0;k<rows.length;k++){
            const row=rows[k], x=start+k;
            if(row.x!==x||row.value!==(x+7)*3||row.active!==(x%3!==1)
                ||!Object.is(row.rem,x%17))throw Error("factory");
        }
    }
    const retained=[];
    function keep(){
        const entries=records(ints,1000,23);
        retained.push(entries[0], entries[42], entries[999]);
        retained.push(new WeakRef(entries[98]));
        entries[20].self=entries[20];
        entries[21].name={key:"abc"};
    }
    for(let i=0;i<24;i++)keep();
    collect();
    for(let i=0;i<retained.length;i+=4){
        if(retained[i].x!==23||retained[i+1].x!==65||retained[i+2].x!==1022
            ||retained[i+3].deref().x!==121)throw Error("lost record");
    }
    return [a,b,effects].join();
    "#,
    );
}

#[test]
fn aliased_registers_and_long_control_flow() {
    differential(
        r#"
    function f(a,b){
        let x=0;
        for(let i=0;i<211;i++){
            if(i&4) x=(x+(a*b-i))|0;
            else if(a) x^=(a<<b)|0;
            else x+=i;
        }
        return x;
    }
    let n=0;
    for(let i=0;i<300;i++)n+=f(i%7, i%37);
    return n;
    "#,
    );
}

#[test]
fn inline_slot_ownership_and_mutating_prototypes() {
    differential(
        r#"
    "use strict";
    const log=[], proto={}, keys=["x","a","b","c","d","e"];
    function write(o,v) { o.x=v; return o.x; }
    function read(o) { return o.x; }
    const objects=[{x:1},{a:1,x:2},{a:1,b:2,c:3,x:4},{a:1,b:2,c:3,d:4,x:5}];
    const values=[1,undefined,null,true,-2.5,"text",Symbol("key"),123n,{p:1}];
    collect();
    for (let i=0;i<350;i++) {
        let o=objects[i%4], v=values[i%values.length];
        if(i===89) Object.seal(objects[1]);
        if(i===102) Object.freeze(objects[3]);
        if(i===134) Object.defineProperty(objects[2],"x",{writable:false});
        if(i===172) {
            delete objects[0].x;
            Object.setPrototypeOf(objects[0],proto);
            Object.defineProperty(proto,"x",{configurable:true,get(){collect();return this.z},set(v){this.z=v}});
        }
        if(i===214) Object.defineProperty(proto,"x",{value:13,writable:false});
        if(i===260) objects[0]=new Proxy({}, {set(t,k,v){log.push(k);return Reflect.set(t,k,v)},get(t,k){return t[k]}});
        try { log.push(write(o,v)===v); } catch(e) { log.push(e.name); }
        if(i%11===0)collect();
        log.push(String(read(o)));
    }
    return log.join();
    "#,
    );
}

#[test]
fn closures_tdz_dense_elements_and_scalar_calls() {
    differential(
        r#"
    const log=[];
    let f=(a,b)=>a+b;
    function invoke(a,b){return f(a,b)}
    function factory(seed){
        let value=seed;
        function get(){return value}
        return (arg)=>{value=arg;return get()};
    }
    const closures=[factory(1),factory(2)];
    function slot(a,i,v){a[i]=v;return a[i]}
    function tdz(){function read(){return x}let r;try{r=read()}catch(e){r=e.name}let x=33;return r+read()}
    let a=[1,2,3];
    for(let i=0;i<400;i++){
        if(i===85)f=(x,y)=>x*y;
        if(i===139)f=(x,y)=>x-y;
        if(i===212)f=(x,y)=>{if(x%2)throw Error("odd");return [x,y]};
        try{log.push(String(invoke(i,i%7===0?2147483647:-i)))}catch(e){log.push(e.message)}
        if(i===92)a[1]=1.5;
        if(i===149)delete a[2];
        if(i===195)a[50000]=9;
        if(i===250)Object.freeze(a);
        const v=i<120?i:{i};
        log.push(slot(a,i%3,v)===v,tdz(),closures[i%2](v)===v);
        if(i%23===0)collect();
    }
    return log.join();
    "#,
    );
}

#[test]
fn counted_edges_survive_collections_in_hot_code() {
    differential(
        r#"
        const base={}, out=[], array=[null,null], old={a:1,b:1,c:1,d:1,x:null};
        function add(o,v){o.item=v;return o.item}
        function set(o,v){o.x=v;array[1]=v;return o.x}
        collect();
        for(let i=0;i<300;i++){
            let x={i}; x.self=x;
            let o={};
            if(i===150)Object.defineProperty(Object.prototype,'item',{
                set(v){this.saved=v},get(){return this.saved},configurable:true
            });
            const r=add(o,x);
            out.push(set(old,r)===r);
            if(i%10===0)collect();
            out.push(old.x.self.i,array[1].i,o.item.i);
        }
        delete Object.prototype.item;
        return out.join();
    "#,
    );
}

#[test]
fn dense_callbacks_reentry_and_record_batches() {
    differential(
        r#"
        const out=[];
        function index(_,i){return i}
        function plus(a,b){return a+b}
        function batch(n){
            const a=[];
            for(let i=0;i<n;i++)a.push({n:i,s:"x"+i,r:i%31,b:i%5!==3});
            return a
        }
        const a=batch(2300);
        collect();
        for(let i=0;i<a.length;i++){
            const o=a[i];
            if(o.n!==i||o.s!=="x"+i||o.r!==i%31||o.b!==(i%5!==3))throw Error("projection")
        }
        for(let j=0;j<90;j++){
            let reads=0;
            const src={length:128};
            if(j%2) Object.setPrototypeOf(src,{get 61(){reads++;return 9}});
            const arr=Array.from(src,index);
            out.push(reads,arr.reduce(plus,0),arr.reduce(plus,2147483640));
            out.push(arr.join(j%2?"":","));
            out.push(arr.join({toString(){arr[17]=-2147483648;delete arr[80];return "-"}}));
            out.push(arr.reduce((a,b,i)=>a+b+i,0));
        }
        return out.join("|");
        "#,
    );
}

#[test]
fn scanning_dense_records_reuses_owning_temporaries() {
    differential(
        r#"
        function find(array, key, i) {
            for(;i < array.length;){
                const item=array[i++];
                if(item!=null && (2 & item.flags)===0 && key==item.key)return i-1;
            }
            return -1
        }
        const a=Array.from({length:200},(_,i)=>i%7===0?null:{key:i,flags:i%4});
        let out=[];
        for(let j=0;j<600;j++){
            if(j===326)delete a[132];
            if(j%60===0)collect();
            out.push(find(a,j%3===0?String(j%200):j%200,0));
        }
        return out.join();
        "#,
    );
}

#[test]
fn polymorphic_calls_keep_the_actual_closure_and_receiver() {
    differential(
        r#"
        function make(v) {
            return function(a,b,c,d,e,f,g,h) {
                'use strict';
                return [v,this===undefined,this && this.x,a,b,c,d,e,f,g,h];
            }
        }
        let fs=[make(1),make(2),make(3),make(4)], o={x:35}, out=[];
        function call(f,i) {return f(i,'str',null,true,2.5,false,{i},i+1)}
        function method(o,i) {return o.fn(i)}
        function globalThisTest(i){return this===globalThis && i>=0}
        for(let i=0;i<400;i++){
            if(i%57===0){fs[i%4]=make(i);collect()}
            o.fn=fs[i%4];
            const r=call(o.fn,i);
            out.push(r[7],r[9].i,r[10],method(o,i).join(),globalThisTest(i));
        }
        return out.join('|');
    "#,
    );
}

#[test]
fn direct_recursion_bails_out_with_live_arguments_and_finally_blocks() {
    differential(
        r#"
        let out=[], hits=0;
        function bottom(x){
            if(x.i%13===0)collect();
            if(x.i%17===0)throw x;
            return x;
        }
        function visit(n,x,a=1) {
            if(n===0)return bottom(x);
            return visit(n-1,x,a+1);
        }
        function outer(x){
            try{return visit(x.i===180?100:4,x,undefined,9)}
            catch(e){return e===x?'same':e.name}
            finally {hits++}
        }
        for(let i=0;i<320;i++){
            const x={i},y=outer(x);
            out.push(y===x?y.i:y);
        }
        return hits+':'+out.join();
    "#,
    );
}

#[test]
fn define_and_set_have_distinct_prototype_and_spill_guards() {
    differential(
        r#"
        let out=[], hits=0, k=Symbol('k');
        function set(o,x){o.e=x;o.f=x;o.g=x;o.h=x;o.i=x;return o}
        function literal(x){return {f:x,[k]:x,g:x,h:x,i:x,j:x,k:x,l:x}}
        function C(x){this.e=x;this.f=x;this.g=x;this.h=x;this.i=x}
        for(let i=0;i<250;i++){
            if(i===80)Object.defineProperty(Object.prototype,'f',{
                configurable:true,get(){return 71},set(v){hits++;this.saved=v}});
            if(i===140)delete Object.prototype.f;
            let x={i}, a={a:1,b:2,c:3,d:4};
            if(i===185)Object.preventExtensions(a);
            if(i===211)Object.freeze(a);
            if(i===218)a=new Proxy(a,{set(t,k,v){out.push(k);return Reflect.set(t,k,v)}});
            const b=literal(x),c=new C(x);set(a,x);
            if(i%19===0)collect();
            out.push(a.f===x,a.g===x,a.i===x,a.saved===x,b.f===x,b.l===x,b[k].i,c.f===x);
        }
        return hits+':'+out.join();
    "#,
    );
}

#[test]
fn named_intrinsics_guard_replacement_and_revocation() {
    differential(
        r#"
        const out=[], original=Array.isArray, same=Object.is, rev=Proxy.revocable([], {});
        function check(a,b){return Array.isArray(a)+':'+Object.is(a,b)}
        for(let i=0;i<280;i++){
            if(i===75){Array.isArray=()=>123;Object.is=()=>234;}
            if(i===112){Array.isArray=original;Object.is=same;}
            if(i===180)rev.revoke();
            try {out.push(check(rev.proxy,{}))} catch(e) {out.push(e.name)}
            out.push(check([],[]),check(-0,+0),check(NaN,NaN));
        }
        return out.join();
    "#,
    );
}

#[test]
fn repeated_catches_release_unwound_arguments_and_registers() {
    differential(
        r#"
        function dive(n,x) {
            if(n===0){if(x.i%50===0)collect();throw x}
            return dive(n-1,x);
        }
        const log=[];
        for(let i=0;i<700;i++){
            const x={i};
            try {log.push(i,dive(i%24,x))}
            catch(e){if(e!==x)throw e;log.push(e.i)}
        }
        return log.join();
    "#,
    );
}

#[test]
fn native_calls_and_heap_appends_are_reached() {
    ENABLED.set(true);
    STATS.set(Some(Stats::default()));
    super::COUNTS.with(|c| c.iter().for_each(|v| v.set(0)));
    let mut ctx = Context::default();
    ctx.eval(Source::from_bytes(
        r#"
        (function(){
            let bias=17;
            function callee(x){x.e=bias;x.f=bias;x.g=bias;return x}
            function relay(f,x){return f(x)}
            for(let i=0;i<800;i++){
                const v=relay(callee,{a:i,b:2,c:3,d:4});
                if(v.a!==i||v.g!==bias)throw Error('bad value');
            }
        })()
    "#,
    ))
    .unwrap();
    let stats = STATS.get().unwrap();
    let (inline, returned) = super::COUNTS.with(|c| (c[8].get(), c[9].get()));
    assert!(inline > 100 && returned > 100);
    assert!(stats.direct + inline > stats.materialized && stats.call_hits + inline > 100);
    assert!(super::COUNTS.with(|c| c[7].get()) > 100);
    STATS.set(None);
}

#[test]
fn constructors_and_for_in_resume_after_side_effects() {
    differential(
        r#"
        function Row(x){this.x=x;this.y=x;this.z=x;this.a=x;this.b=x}
        function build(i){return new Row(i)}
        function array(n){return new Array(n)}
        function keys(o,i){
            let s='';
            for(const k in o){
                if(i===133 && k==='x')delete o.y;
                if(i%47===0)collect();
                s+=k+o[k];
                if(i%11===0)break;
            }
            return s;
        }
        const out=[];
        for(let i=0;i<350;i++){
            if(i===120)Row.prototype={inherited:8};
            if(i===150)Object.defineProperty(Row.prototype,'y',{
                set(v){this.other=v+2},get(){return this.other},configurable:true});
            if(i===200)Row.prototype=null;
            let row=build(i);
            if(i===290)row=new Proxy(row,{ownKeys(t){return Reflect.ownKeys(t).reverse()}});
            out.push(keys(row,i),row.x,row.y,array(i%17).length);
        }
        return out.join();
    "#,
    );
}

#[test]
fn native_calls_survive_stack_growth_and_handler_materialization() {
    differential(
        r#"
        function inner(i,d,target) {
            if (d) return inner(i,d-1,target)+1;
            if (!(i%53)) {collect(); throw target}
            if (!(i%37)) {
                const stack=new Error('probe').stack;
                if (!stack.includes('inner') || !stack.includes('outer')) throw Error('stack');
            }
            return target.value;
        }
        function outer(i) {
            const obj={value:i};
            try {return inner(i,i%24,obj)}
            catch(e) {if(e!==obj)throw e;return -1}
            finally {obj.value++}
        }
        let result=0;
        for(let i=0;i<1200;i++)result+=outer(i);
        return result;
    "#,
    );
}

#[test]
fn spill_growth_and_keyed_loads_across_collections() {
    differential(
        r#"
        const sym=Symbol('x');
        function make(i) {
            const o={a:i,b:1,c:2,d:3,e:4,f:5};
            o[sym]=i;
            for(let j=0;j<30;j++) o['q'+j]=j;
            let clone={...o};
            delete clone.q7;
            Object.defineProperty(clone,'f',{get(){return i+1}});
            if(i%67===0)collect();
            return clone;
        }
        function read(o,k){return k in o ? o[k] : -1}
        let out=0;
        for(let i=0;i<500;i++){
            const o=make(i);
            for(const k of ['a','q3','q7','q27','f',sym])out+=read(o,k);
        }
        return out;
    "#,
    );
}

#[test]
fn deferred_scope_and_argument_aliases() {
    differential(
        r#"
        function capture(x,y){
            const args=arguments;
            args[0]=y;
            { let z=x+3;
              if (!(x%71)) collect();
              return function(){return args[0]+z};
            }
        }
        function fill(n){
            const a=new Array(n);
            for(let i=0;i<n;i++)a[i]=capture(i,i+1);
            return a;
        }
        let result=0;
        for(let i=0;i<400;i++){
            const a=fill(7);
            for(const f of a)result+=f();
        }
        return result;
    "#,
    );
}

#[test]
fn cold_global_misses_still_consult_the_host_after_warmup() {
    use crate::{JsResult, JsString, context::HostHooks, property::Attribute};
    use std::{cell::Cell, rc::Rc};

    struct Hooks(Cell<bool>);
    impl HostHooks for Hooks {
        fn resolve_lazy_global(&self, name: &JsString, ctx: &mut Context) -> JsResult<bool> {
            if name != &js_string!("lateGlobal") || self.0.replace(true) {
                return Ok(false);
            }
            ctx.register_global_property(name.clone(), 37, Attribute::all())?;
            Ok(true)
        }
    }
    ENABLED.set(true);
    let mut ctx = Context::builder()
        .host_hooks(Rc::new(Hooks(Cell::new(false))))
        .build()
        .unwrap();
    let result = ctx
        .eval(Source::from_bytes(
            r#"
        function lookup(i) { if (i === 257) return globalThis.lateGlobal; return 0 }
        let count = 0;
        for (let i = 0; i < 300; ++i) count += lookup(i);
        count
    "#,
        ))
        .unwrap();
    assert!(MAPPED.get() > 0);
    assert_eq!(result.as_number(), Some(37.));
}

#[test]
fn field_copies_guard_aliasing_getters_and_read_only_slots() {
    differential(
        r#"
        let effects=0;
        function copy(a,b) {
            b.a=a.a; b.f=a.b; b.g=a.c; b.h=a.a; b.i=a.d;
            return b;
        }
        let sum=0;
        for (let i=0;i<600;i++) {
            let a={a:"s"+i,b:{i},c:123n,d:i,e:4};
            let b=i%3?a:{a:"",b:2,c:3,d:4,e:5};
            if(i%11===0)Object.defineProperty(a,'c',{get(){effects++;collect();return 7n}});
            if(i%7===0)Object.defineProperty(b,'g',{set(v){effects+=Number(v)}});
            if(i%13===0)Object.freeze(b);
            let result=copy(a,b);
            sum+=result.a.length+(result.f?.i||0)+(result.i||0);
        }
        return [sum,effects].join();
    "#,
    );
}

#[test]
fn cyclic_spilled_records_keep_only_live_weak_targets() {
    ENABLED.set(true);
    let mut ctx = Context::default();
    ctx.eval(Source::from_bytes(
        r#"
        let seen=new Set(), duplicates=0, weak=[], kept=[];
        const reg=new FinalizationRegistry(i=>{if(seen.has(i))duplicates++;seen.add(i)});
        function enroll(i) {
            let target={i,a:{},b:2,c:3,d:4,e:5,f:6,g:7,h:8};
            target.a.back=target;
            reg.register(target,i);
            weak.push(new WeakRef(target));
            if(i%4===0)kept.push(target);
        }
        for(let i=0;i<512;i++)enroll(i);
    "#,
    ))
    .unwrap();
    for expected in ["384,0,128,true", "512,0,0,true"] {
        ctx.clear_kept_objects();
        boa_gc::force_collect();
        ctx.run_jobs().unwrap();
        let result=ctx.eval(Source::from_bytes(r#"
            [seen.size,duplicates,weak.filter(w=>w.deref()).length,kept.every(o=>o.a.back===o)].join()
        "#)).unwrap();
        assert_eq!(
            result.as_string().unwrap().to_std_string_escaped(),
            expected
        );
        ctx.eval(Source::from_bytes("kept.length=0")).unwrap();
    }
    drop(ctx);
    boa_gc::force_collect();
    assert_eq!(boa_gc::managed_heap_bytes(), (0, 0));
    assert_eq!(MAPPED.get(), 0);
}

#[test]
fn hot_branches_preserve_nan_zero_coercion_and_string_ownership() {
    differential(
        r#"
        function branch(a,b) {
            let v = 0;
            if (a != b) v++;
            if (a == null) v+=2;
            if (!a) v+=4;
            switch(a) {
                case b: v+=8; break;
                case 'same length': v+=16; break;
                case -0: v+=32;
            }
            return v;
        }
        const s='same length', o={}, t=Symbol(), a=[o,{},true,false,0,-0,NaN,Infinity,
            -Infinity,null,undefined,'',s,('!'+s).slice(1),'else length',23n,0n,t,Symbol(),
            {valueOf(){return 0}}];
        let result=0;
        for(let i=0;i<5000;i++){
            result=(result*31+branch(a[i%20],a[(i/20|0)%20]))|0;
            if(!(i%500))collect();
        }
        return result;
    "#,
    );
}

#[test]
fn initialized_bindings_and_argument_moves_survive_promotion_and_collection() {
    differential(
        r#"
        function build(a,b,c,d,e) {
            var b, x=a, y=b, z=c;
            const o={v:d};
            return function(k) {
                x=(x+1)|0;
                y=k ? 'value' : b;
                z=o.v;
                return [x,y,z,e,arguments.length].join(':');
            }
        }
        let fs=[];
        for (let i=0;i<500;i++) {
            fs.push(i&1 ? build(i,'a',{},i*2,1n) : build(i));
            if(i%51===0)collect();
        }
        collect();
        return fs.map((f,i)=>f(i&1)+f(true)).join('/');
    "#,
    );
}

#[test]
fn iterator_cursor_survives_holes_shrink_replacement_and_prototype_changes() {
    differential(
        r#"
        function run(a,o,change) {
            let s='';
            for (const v of a) {
                s+=v;
                if (change && v===1) {
                    delete a[1]; a.length=3;
                    Object.defineProperty(a,'2',{get(){collect();return 'G'}});
                }
            }
            for (const k in o) {
                s+=k;
                if(change && k==='a'){delete o.b; Object.getPrototypeOf(o).late=1;}
            }
            return s;
        }
        let r='';
        for(let i=0;i<320;i++) {
            const proto={},o=i%17===0?Object.assign(Object.create(proto),{a:1,b:2,c:3}):{a:1,b:2,c:3};
            r+=run(i%2?[1,2,3,4]:[1,'s',{},4],o,i%17===0);
        }
        return r;
    "#,
    );
}

#[test]
fn deferred_native_getter_inspection_reentry_and_throw() {
    fn exercise(enabled: bool) -> String {
        ENABLED.set(enabled);
        STATS.set(Some(Stats::default()));
        let mut ctx = Context::default();
        ctx.register_global_builtin_callable(
            js_string!("observe"),
            0,
            NativeFunction::from_fn_ptr(|this, _, ctx| {
                boa_gc::force_collect();
                let depth = ctx.stack_trace().count();
                let callback = this
                    .as_object()
                    .unwrap()
                    .get(js_string!("callback"), ctx)?
                    .as_object()
                    .unwrap();
                callback.call(this, &[depth.into()], ctx)
            }),
        )
        .unwrap();
        ctx.register_global_builtin_callable(
            js_string!("leaf"),
            0,
            NativeFunction::from_fn_ptr(|_, _, _| Ok(17.into())),
        )
        .unwrap();
        ctx.register_global_builtin_callable(
            js_string!("fail"),
            0,
            NativeFunction::from_fn_ptr(|_, _, _| {
                Err(crate::JsNativeError::typ()
                    .with_message("host failed")
                    .into())
            }),
        )
        .unwrap();
        let result=ctx.eval(Source::from_bytes(r#"
            (() => {
                const proto={};
                Object.defineProperties(proto,{x:{get:leaf},y:{get:observe},z:{get:fail}});
                const o=Object.create(proto);
                o.callback=function nested(n) {
                    const s=String(new Error().stack);
                    return [n,s.includes('middle'),s.includes('read'),s.includes('outer')].join(':');
                };
                function read(o,i) {const a=o.x; if(i===1)return o.y; if(i===2)return o.z; return a+1;}
                function middle(o,i) {return read(o,i);}
                function outer(o,i) {try{return middle(o,i)}catch(e){return e.message+':'+String(e.stack).includes('read')}}
                let a=[];
                for(let i=0;i<600;i++) a.push(outer(o,i%10));
                return a.join(',');
            })()
        "#)).unwrap().to_string(&mut ctx).unwrap().to_std_string_escaped();
        if enabled {
            let stats = STATS.get().unwrap();
            assert!(stats.host_returns > 100);
            assert!(stats.host_restores > 50);
        }
        STATS.set(None);
        drop(ctx);
        boa_gc::force_collect();
        assert_eq!(MAPPED.get(), 0);
        result
    }
    let reference = exercise(false);
    assert!(reference.contains("host failed"));
    assert_eq!(exercise(true), reference);
}

#[test]
fn mapped_length_guards_and_parameter_map_deletions() {
    differential(
        r#"
        function short(a, b, c) {
            const obj = arguments;
            obj[0] = 7;
            delete obj[1];
            obj[1] = 9;
            if (c === 1) delete obj.length;
            if (c === 2) Object.defineProperty(obj, 'length', {get(){collect();return 'changed'}});
            if (c === 3) obj.length = 'other';
            return [a, b, obj[1], obj.length].join('/');
        }
        function long(a, b, c, d, e, f, g) {
            arguments[6] = 8;
            delete arguments[5];
            arguments[5] = 7;
            return [f, g, arguments[5], arguments.length].join('/');
        }
        let s='';
        for(let i=0;i<500;i++) s+=short(1,2,i%11)+long(0,1,2,3,4,5,6);
        return s;
        "#,
    );
}
