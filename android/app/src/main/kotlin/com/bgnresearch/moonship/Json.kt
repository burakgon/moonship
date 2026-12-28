package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException
import org.json.JSONArray
import org.json.JSONObject

internal fun JSONObject.text(key: String, most: Int = 4096) = (opt(key) as? String)?.take(most).orEmpty()
internal fun JSONObject.whole(key: String) = (opt(key) as? Number)?.toLong()?.takeIf { it in 0..9_000_000_000_000_000L } ?: 0L
internal fun JSONArray?.objects(most: Int = 500): List<JSONObject> =
    if (this == null) emptyList() else (0 until minOf(length(), most)).mapNotNull { optJSONObject(it) }
internal fun JSONArray?.strings(most: Int = 500): List<String> =
    if (this == null) emptyList() else (0 until minOf(length(), most)).mapNotNull { opt(it) as? String }

/** Why a request failed, as its computer said it where it did. */
internal fun Exception.remoteWords(): String? = (this as? LinkException)?.takeIf { it.failure == Failure.Remote }?.detail
