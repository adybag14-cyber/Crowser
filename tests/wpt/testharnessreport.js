// The WPT vendor hook. Keep testharness.js and the test files untouched.
setup({output:false, timeout_multiplier:document.querySelector('meta[name=timeout][content=long]') ? 1/3 : 0.5});
add_completion_callback((tests,status)=>{
  const failed=tests.filter(t=>t.status!==0);
  window.__crowserReport={
    status:status.status, message:String(status.message||'').slice(0,240), total:tests.length, passed:tests.length-failed.length,
    failures:failed.slice(0,3).map(t=>[String(t.name).slice(0,180),t.status,String(t.message||"").slice(0,160)])
  };
});
