package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.Failure
import com.bgnresearch.moonship.bridge.LinkException

/** Allow live selection, receipts and browser state to evolve independently
 * while a form is on screen. A changed address, policy, login or identity
 * requires the person to start a new review. */
internal fun Profile.sameConfiguration(other: Profile): Boolean =
    copy(selected = other.selected, receipts = other.receipts, web = other.web) == other

internal fun Profile.keepActivity(current: Profile): Profile =
    if (sameTarget(current)) copy(selected = current.selected, receipts = current.receipts, web = current.web)
    else copy(selected = null, receipts = emptyMap(), web = emptyList())

internal class AddressReview(private val target: Computer?) {
    private val original = target?.profile
    fun check(fleet: Fleet, owner: Panel) {
        if (fleet.locked || fleet.panel !== owner || target != null && (
                fleet.lookup(target.id) !== target || original?.sameConfiguration(target.profile) != true
            )
        ) throw LinkException(Failure.Conflict)
    }
}
