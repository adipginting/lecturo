package com.adipginting.lecturo.chat

import com.adipginting.lecturo.util.formatTokenCount

/** "8k", "32k", "3.4k", or the count itself for small budgets. */
fun compactTokenCount(tokens: Int): String = when {
    tokens >= 1_000 && tokens % 1_000 == 0 -> "${tokens / 1_000}k"
    tokens >= 1_000 -> "%.1fk".format(tokens / 1_000.0)
    else -> "$tokens"
}

/**
 * The labelled context meter: what the next message will carry, against the
 * budget where compaction takes over. "Context ~8.0k / 32k".
 */
fun contextMeterLabel(tokens: Int, budget: Int): String =
    "Context ${formatTokenCount(tokens)} / ${compactTokenCount(budget)}"
