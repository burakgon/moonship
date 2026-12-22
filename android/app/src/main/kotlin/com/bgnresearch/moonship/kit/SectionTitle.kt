package com.bgnresearch.moonship.kit

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import com.bgnresearch.moonship.ink

/** The name of a list's part in the list's own words, and no bar of colour: "Waiting for you", "What happened". */
@Composable
internal fun SectionTitle(title: String, modifier: Modifier = Modifier, tag: String = "") =
    NameText(title, modifier.fillMaxWidth().tagged(tag).semantics { heading() }.padding(start = Measure.margin, end = Measure.margin, top = 12.dp, bottom = 4.dp),
        color = ink.muted, style = Type.second.copy(fontWeight = FontWeight.Bold))
