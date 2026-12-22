package com.bgnresearch.moonship

import androidx.compose.foundation.layout.*
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp

@Composable
internal fun Locked(unlock: () -> Unit) {
    Column(
        Modifier.fillMaxSize().padding(24.dp), verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Glyph(G.LockKeyhole, size = 44.dp)
        Spacer(Modifier.height(18.dp))
        Text(t(R.string.locked_title), fontSize = 24.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(8.dp))
        Text(t(R.string.unlock_hint), color = ink.muted, textAlign = TextAlign.Center)
        Spacer(Modifier.height(26.dp))
        Action(t(R.string.unlock), icon = G.FingerprintPattern, modifier = Modifier.widthIn(max = 320.dp), onClick = unlock)
    }
}
