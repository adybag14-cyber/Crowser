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
