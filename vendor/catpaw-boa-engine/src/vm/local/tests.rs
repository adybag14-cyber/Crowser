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
