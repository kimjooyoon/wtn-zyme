def mac: (.labels|index("macos-15"))!=null;
def unbound: ((.runner_name//"")=="") and ((.steps//[])|length)==0;
def seconds: fromdateiso8601;
def start: (.created_at|seconds);
def stop: if .completed_at then (.completed_at|seconds) else now end;
[.jobs[]|select(mac and (.name|test("^z[0-7]$")) and (.conclusion!="cancelled" or unbound))] as $m |
if any($m[];unbound and .status=="completed" and (.conclusion=="failure" or .conclusion=="cancelled") and (stop-start)>=120) then "capacity"
elif any($m[];(unbound and .status=="queued" and (stop-start)>=120) or (.started_at and ((.started_at|seconds)-start)>=120)) then "queue"
elif ($m|length)>0 and all($m[];(.runner_name//"")!="") then "acquired"
else "empty" end
