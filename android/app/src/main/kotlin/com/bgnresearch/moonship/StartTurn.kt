package com.bgnresearch.moonship

import com.bgnresearch.moonship.bridge.TurnLook

/** A conversation without a project, as its computer told of it, on the page of where it goes on; and what was chosen there of the folders it has of its own. */
internal class StartTurn(
    val look: TurnLook,
    /** The one that becomes the project as it is; null where a new folder does, or another project is gone on in. */
    val own: TurnLook.Own? = null,
    /** It has folders of its own, and nobody can tell in which one it works: that is the person's to say. */
    val neither: Boolean = false,
    /** The one that is offered beside a new folder: the last that was chosen of them. */
    val beside: TurnLook.Own? = own,
)
