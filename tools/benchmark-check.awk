# Read the game's CSV stdout followed by its diagnostic stderr.
# An empty views value selects the original overview / saddle benchmark.
BEGIN {
    FS = ","
    cameras = (views == "" ? "alternating" : "riders")
    if (views == "") views = 1
}
function fail(reason) {
    print "benchmark: " reason > "/dev/stderr"
    failed = 1
}
{ sub(/\r$/, "") }
/^benchmark profile=/ {
    if (!index($0, " views=" views " cameras=" cameras " ")) fail("unexpected cameras")
    metadata++
}
/^window,frames,/ {
    for (i = 1; i <= NF; ++i) col[$i] = i
    width = NF
    headers++
}
/^[12],/ {
    w = $1
    if (!width || NF != width) fail("unexpected CSV width")
    if (++rows[w] != 1) fail("duplicate window " w)
    for (i = 1; i <= NF; ++i)
        if ($i !~ /^[0-9]+([.][0-9]+)?$/) fail("invalid measurement in column " i)
    if ($2 < 1 || $(col["views"]) != views) fail("empty window or incorrect seat count")
    if ($(col["interval_p95_ms"]) > $(col["interval_p99_ms"]) ||
        $(col["interval_p99_ms"]) > $(col["interval_max_ms"])) fail("intervals out of order")
    if (cameras == "riders" && $(col["arena_overview_p99_ms"]) != 0) fail("unexpected overview")
    expected[w] = $(col["hitches_over_100ms"])
    frames[w] = $2
}
/^hitch / {
    if (!match($0, /^hitch window=[12] frame=[0-9]+ time_s=[0-9.]+ match=[0-9]+ seed=[0-9]+ tick=[0-9]+ camera=(rider|overview) interval_ms=[0-9.]+ /)) {
        fail("incomplete hitch record")
        next
    }
    split($0, fields, /[ =]/)
    w = fields[3]
    frame = fields[5]
    if (frame+0 < 1 || frame+0 > frames[w] || seen[w,frame]++) fail("invalid hitch frame")
    if (fields[17]+0 < 100) fail("hitch shorter than threshold")
    hitches[w]++
}
END {
    if (headers != 1 || metadata != 1) fail("missing or duplicate header")
    needed = split("views interval_p95_ms interval_p99_ms interval_max_ms arena_overview_p99_ms hitches_over_100ms", names, " ")
    for (i = 1; i <= needed; ++i) if (!col[names[i]]) fail("missing " names[i])
    for (w = 1; w <= 2; ++w) {
        if (rows[w] != 1) fail("missing window " w)
        if (hitches[w]+0 != expected[w]+0) fail("hitch count disagrees with window " w)
    }
    exit failed
}
