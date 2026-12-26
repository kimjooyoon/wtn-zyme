select(.v==1 and .protocols==["2025-03-26","2025-06-18","2025-11-25"] and
  .lf_B==[8192,65536] and .sessions==780 and .closed==4 and
  .fields==["request_B","accepted","refused","silent","response_sum_B","feedback_peak_B"] and
  (.sha256|test("^[a-f0-9]{64}$")) and
  (.rows|map(.[0]))==[256,1024,4094,4095,4096,4097,5572,8191,8192,8193,16384,32768,65536] and
  all(.rows[]; length==6 and .[1:4]==(if .[0]<=8192 then [48,0,12] else [0,48,12] end) and
    all(.[4:][];type=="number" and floor==. and .>0)) and
  (.rows|group_by(.[0]<=8192)|all(.[]; (map(.[4])|unique|length)==1)))
