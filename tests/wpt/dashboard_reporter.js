// Report the tests that actually ran. Keep the suite's normal and long
// timeout settings. The parent collects all subtest names and statuses.
setup({output:false});
add_completion_callback((tests,status)=>{
  const subtests = tests.map(t=>[String(t.name),t.status]);
  const failed=tests.filter(t=>t.status!==0);
  window.__crowserReport={
    status:status.status, message:String(status.message||'').slice(0,240),
    total:subtests.length, passed:subtests.length-failed.length,
    subtests, failures:failed.slice(0,3).map(t=>[String(t.name).slice(0,180),t.status,String(t.message||'').slice(0,160)])
  };
});
