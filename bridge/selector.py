import json
from pathlib import Path
from statistics import median


def select(c, report, defaults=(4, 5, 70, 71)):
    code = c(19, json.loads(Path("ci/5.json").read_bytes()))[1]
    route = []
    for default in defaults:
        inputs = []
        for k in [default, default + 2]:
            for name in ["samples_ns", "samples_rss"]:
                values = report[name][f"bridge.{k}"]
                assert len(values) == report["repeats"] and all(type(x) is int and x > 0 for x in values)
                inputs.append(int(median(values)))
        trace = c(34, code, [*inputs, default], [])
        selected = trace[3][1][0][1]
        expected = default + 2 * int(inputs[0] * inputs[1] >= inputs[2] * inputs[3])
        assert trace[3] == [1, [[0, expected]]] and selected in (default, default + 2)
        route.append([selected, inputs, trace])
    return route
