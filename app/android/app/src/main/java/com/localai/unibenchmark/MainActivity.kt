package com.localai.unibenchmark

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.*
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.*
import androidx.compose.runtime.*
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext
import org.json.JSONObject

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        Engine.init(this)
        setContent { MaterialTheme { App() } }
    }
}

enum class Screen(val label: String) {
    Home("首页"), Device("设备"), Run("跑分"), Results("结果"),
    History("历史"), Ai("AI 详情"), Settings("设置")
}

@Composable
fun App() {
    var screen by remember { mutableStateOf(Screen.Home) }
    var resultJson by remember { mutableStateOf<String?>(null) }
    Scaffold(
        bottomBar = {
            NavigationBar {
                Screen.entries.forEach { s ->
                    NavigationBarItem(selected = screen == s, onClick = { screen = s },
                        label = { Text(s.label, fontSize = 10.sp) }, icon = {})
                }
            }
        }
    ) { pad ->
        Box(Modifier.padding(pad).padding(16.dp)) {
            when (screen) {
                Screen.Home -> HomeScreen { screen = Screen.Run }
                Screen.Device -> DeviceScreen()
                Screen.Run -> RunScreen(onResult = { resultJson = it; screen = Screen.Results })
                Screen.Results -> ResultsScreen(resultJson)
                Screen.History -> HistoryScreen { resultJson = it; screen = Screen.Results }
                Screen.Ai -> AiScreen(resultJson)
                Screen.Settings -> SettingsScreen()
            }
        }
    }
}

@Composable fun HomeScreen(go: () -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Text("UniBenchmark", fontSize = 28.sp, fontWeight = FontWeight.Bold)
        Text("统一基准协议 UBP-1.0 · 评分 UBS-1.0 · 参考设备 Apple M4")
        Text("Kotlin + Compose 原生 · Rust 核心 · JNI · 真实计算")
        Button(onClick = go) { Text("开始跑分") }
        Text("Core ${Engine.nativeCoreVersion()} · ABI ${Engine.nativeAbiVersion()}", fontSize = 12.sp)
    }
}

@Composable fun DeviceScreen() {
    var json by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { json = withContext(Dispatchers.IO) { Engine.nativeDevice(Engine.handle) } }
    val obj = remember(json) { json?.let { JSONObject(it) } }
    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        item { Text("设备信息", fontSize = 22.sp, fontWeight = FontWeight.Bold) }
        obj?.let { o ->
            items(o.keys().asSequence().toList()) { k ->
                Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
                    Text(k, fontSize = 13.sp); Text(o.get(k).toString(), fontSize = 13.sp)
                }
            }
        }
    }
}

@Composable fun RunScreen(onResult: (String) -> Unit) {
    var cpu by remember { mutableStateOf(true) }
    var mem by remember { mutableStateOf(true) }
    var sto by remember { mutableStateOf(true) }
    var ai by remember { mutableStateOf(true) }
    var running by remember { mutableStateOf(false) }
    var runId by remember { mutableStateOf(0L) }
    var progress by remember { mutableStateOf(0.0) }
    var cur by remember { mutableStateOf("") }
    var status by remember { mutableStateOf("就绪") }
    val live = remember { mutableStateListOf<String>() }

    LaunchedEffect(running, runId) {
        if (!running) return@LaunchedEffect
        while (true) {
            val p = withContext(Dispatchers.IO) { Engine.nativeProgress(Engine.handle, runId) }
            if (p != null) {
                val o = JSONObject(p)
                progress = o.optDouble("progress", 0.0)
                cur = "${o.optString("module")} / ${o.optString("test")}"
                if (o.optString("status") != "running") {
                    status = o.optString("status")
                    val r = withContext(Dispatchers.IO) { Engine.nativeResult(Engine.handle, runId) }
                    running = false
                    if (r != null) onResult(r)
                    break
                }
            }
            delay(250)
        }
    }

    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text("跑分", fontSize = 22.sp, fontWeight = FontWeight.Bold)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(cpu, { cpu = !cpu }, { Text("CPU") })
            FilterChip(mem, { mem = !mem }, { Text("内存") })
            FilterChip(sto, { sto = !sto }, { Text("存储") })
            FilterChip(ai, { ai = !ai }, { Text("AI") })
        }
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Button(enabled = !running, onClick = {
                live.clear()
                val req = Engine.buildRequest(cpu, mem, sto, ai, "cpu", 4, 30, "UBP-1.0")
                val id = Engine.nativeStart(Engine.handle, req)
                if (id > 0) { runId = id; running = true; status = "测试进行中" }
                else status = "启动失败: ${Engine.nativeLastError(Engine.handle)}"
            }) { Text("开始测试") }
            Button(enabled = running, onClick = { Engine.nativeCancel(Engine.handle, runId) }) { Text("取消") }
        }
        LinearProgressIndicator(progress = { progress.toFloat() }, modifier = Modifier.fillMaxWidth())
        Text("$cur  ${(progress * 100).toInt()}%  · $status", fontSize = 12.sp)
        LazyColumn(Modifier.weight(1f)) {
            items(live) { Text(it, fontSize = 12.sp) }
        }
    }
}

@Composable fun ResultsScreen(json: String?) {
    if (json == null) { Text("暂无结果"); return }
    val o = remember(json) { JSONObject(json) }
    val scores = o.optJSONObject("scores")
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("测试结果", fontSize = 22.sp, fontWeight = FontWeight.Bold)
        val overall = scores?.opt("overall_v1")
        val total = if (overall != null && overall != JSONObject.NULL) overall else scores?.opt("total")
        Text("Overall: $total", fontSize = 32.sp, fontWeight = FontWeight.Bold)
        Text("${o.optString("protocol_id")} / ${o.optString("score_schema_id")} · 算法 v${o.optInt("algo_version")}", fontSize = 12.sp)
        val mods = o.optJSONArray("modules")
        if (mods != null) for (i in 0 until mods.length()) {
            val m = mods.getJSONObject(i)
            Text("${m.optString("id")}: ${m.opt("score")}", fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable fun HistoryScreen(open: (String) -> Unit) {
    var json by remember { mutableStateOf<String?>(null) }
    LaunchedEffect(Unit) { json = withContext(Dispatchers.IO) { Engine.nativeHistory(Engine.handle, 50) } }
    val runs = remember(json) { json?.let { JSONObject(it).optJSONArray("runs") } }
    LazyColumn(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        item { Text("历史记录", fontSize = 22.sp, fontWeight = FontWeight.Bold) }
        if (runs != null) for (i in 0 until runs.length()) {
            val r = runs.getJSONObject(i)
            item {
                TextButton(onClick = {
                    val res = Engine.nativeResult(Engine.handle, r.optLong("run_id"))
                    if (res != null) open(res)
                }) { Text("#${r.optLong("run_id")} · ${r.optString("status")} · ${r.opt("total_score")}") }
            }
        }
    }
}

@Composable fun AiScreen(json: String?) {
    if (json == null) { Text("暂无 AI 结果"); return }
    val o = remember(json) { JSONObject(json) }
    val mods = o.optJSONArray("modules")
    var ai: JSONObject? = null
    if (mods != null) for (i in 0 until mods.length())
        if (mods.getJSONObject(i).optString("id") == "ai") ai = mods.getJSONObject(i)
    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        Text("AI Benchmark 详情", fontSize = 22.sp, fontWeight = FontWeight.Bold)
        ai?.let { m ->
            val ex = m.optJSONObject("extra")
            Text("模型: ${ex?.optString("model_desc")} · SHA ${ex?.optString("model_sha256")?.take(16)}…", fontSize = 12.sp)
            Text("Micro-Model 测试档（28M），不代表大模型能力", fontSize = 12.sp)
            val tests = m.optJSONArray("tests")
            if (tests != null) for (i in 0 until tests.length()) {
                val t = tests.getJSONObject(i)
                Text("${t.optString("id")}: ${t.optDouble("value")} ${t.optString("unit")} → ${t.opt("score")}")
            }
        }
    }
}

@Composable fun SettingsScreen() {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Text("设置", fontSize = 22.sp, fontWeight = FontWeight.Bold)
        Text("模型: ${Engine.modelPath ?: "未找到"}", fontSize = 12.sp)
        Text("协议: UBP-1.0 / UBS-1.0（固定）")
        Text("排行榜预留：统一 JSON 报告，未来接入需用户主动授权。", fontSize = 12.sp)
        Text("沙盒：模型与历史均在应用私有目录；无额外权限申请。", fontSize = 12.sp)
    }
}