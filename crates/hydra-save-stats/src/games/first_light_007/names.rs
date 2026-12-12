//! Names for the game's 64-bit template ids (outfits, outfit sets, gadgets,
//! firearms, quest, set-piece and throwable items).
//!
//! An id is IOI's runtime resource id of the item's template: the first 8
//! bytes of the MD5 of the lower-cased resource path, with the first byte set
//! to `0x01` for this game. The names are the template entity names from
//! github.com/glacier-modding/Bond-Hashes (`paths/TEMP.json`, `paths/TBLU.json`,
//! commit a3140775, MIT, Copyright (c) 2023+ Glacier Modding). Each id below
//! was computed from that public path, as
//! `[assembly:/<template>.template?/<name>.entitytemplate].entitytemplate`,
//! and also `.entityresource` for outfit sets (the form slots store).
//! Generated: every name in the listed templates, not only ids seen in saves.

/// `(id, template name)`, sorted by id.
const NAMES: [(u64, &str); 306] = [
    (
        0x01002e53b41d1e1f,
        "outfit_lotus_hero_bond_apartment_v3_male_reg_v0",
    ),
    (
        0x0101431d61a2110c,
        "outfit_cocacolazz_skin4_hero_bond_male_reg_v0",
    ),
    (
        0x0101aba28e1b136f,
        "outfit_ivy_nojacket_wet_hero_bond_male_reg_v0",
    ),
    (
        0x01048cb04484178b,
        "outfit_orchid_hero_bond_divingsuit_nomask_male_reg_v0",
    ),
    (0x0104964e0ec7a30d, "throwable_instance_rose_pot_01"),
    (0x0104f2d1c752b7a4, "throwable_instance_brick"),
    (0x0105a250cb274b6a, "quest_item_online_datadisk_a"),
    (
        0x0107de3f26e3e67a,
        "outfitset_lotusmidhub_hero_bond_male_reg",
    ),
    (0x010829378e450ccb, "outfit_tacsim_hero_bond_male_reg_v0"),
    (0x01086ba59815f5ff, "quest_item_online_datadisk_c"),
    (0x010910d37231ac7c, "itemhelper_reachablevolume"),
    (
        0x0109932b7fc1dbcd,
        "outfit_reward_espresso_command_male_reg_v0",
    ),
    (
        0x010a9ec4b6d7ce0f,
        "outfit_magnolia_hero_bond_evening_nowatch_male_reg_v0",
    ),
    (
        0x010aa425d9c1b961,
        "outfitset_lotustraining_hero_bond_training_male_reg_v0",
    ),
    (0x010aad2c2c623375, "firearm_instance_mp5"),
    (
        0x010abe3f66032326,
        "firearm_instance_lightpistol_largemag_a",
    ),
    (
        0x010b3302f53e69b0,
        "outfit_rose_hero_bond_limodriver_bloody_male_reg_v0",
    ),
    (0x010c68501ebdd75e, "throwable_instance_poolball_10"),
    (0x010cd928272a0c5a, "outfit_ivy_hero_bond_male_reg_v0"),
    (
        0x010d0d36dcb72fd9,
        "outfit_reward_cocacolazz_skin1_male_reg_v0",
    ),
    (0x010d8295a99561ab, "firearm_instance_heavypistol_50cal_a"),
    (0x010db0a3eb45a100, "firearm_instance_smg_military_a"),
    (
        0x010e19a607ec3e63,
        "quest_item_orchid_gatehouse_idbracelet_stvincent",
    ),
    (
        0x010e54a4b755ec2a,
        "outfit_reward_cocacolazz_skin2_male_reg_v0",
    ),
    (
        0x010e8734d2782c68,
        "outfit_reward_hero_bond_tux_black_male_reg_v0",
    ),
    (0x0110285af7a95a01, "firearm_instance_ar_pirate_a"),
    (
        0x0111c3681b114f65,
        "outfit_rose_hero_bond_limodriver_damaged_nowatch_male_reg_v0",
    ),
    (0x0111d64903d615ed, "throwable_instance_cigarbox"),
    (0x011351845a84165a, "throwable_poolball_base_logic"),
    (
        0x0113880f066c44e6,
        "outfit_magnolia_hero_bond_evening_openjacket_tied_male_reg_v0",
    ),
    (
        0x0113d2bf490aadb7,
        "outfit_clover_hero_bond_wet_male_reg_v2",
    ),
    (
        0x011500b33de5d4dc,
        "outfit_reward_rose_hero_bond_limodriver_nohat_male_reg_v0",
    ),
    (
        0x011626f3d0a25ff4,
        "firearm_instance_sniperrifle_greenway_a",
    ),
    (0x01184198e788a09e, "firearm_instance_ar_burst_a"),
    (0x0118567be314016d, "outfit_lavender_hero_bond_male_reg_v0"),
    (0x011b45654672a22d, "outfit_sunflower_hero_bond_male_reg_v0"),
    (
        0x011b47d61a0d8591,
        "outfit_pepper_hero_bond_dirty_male_reg_v0",
    ),
    (0x011b83c48dac20ca, "gadget_instance_shockwave"),
    (0x011bde66c1479153, "quest_item_bluebell_locker_key"),
    (
        0x011ca48f0b5553c0,
        "firearm_instance_ar_military_flashlight",
    ),
    (0x011d79949f86ca11, "outfit_pepper_hero_bond_male_reg_v2"),
    (
        0x011e4d5f9d5a9c24,
        "outfit_savannah_bloom_hero_bond_male_reg_v0",
    ),
    (0x011f0e7e73a1aeed, "quest_item_keycard_rose_laundry"),
    (0x011f105996076d3a, "outfit_reward_ceo_jacket_male_reg_v0"),
    (
        0x011f982407c96058,
        "outfit_clover_hero_bond_jacket_male_reg_v0",
    ),
    (
        0x01203b701f173f1f,
        "outfit_magnolia_hero_bond_evening_male_reg_v0",
    ),
    (0x0121f18b9c4c8338, "quest_item_keycard_pepper_cafestairs"),
    (
        0x012280bfc12dfb14,
        "outfitset_lotusclub_pre_hero_bond_male_reg",
    ),
    (0x0122c4217dfb0eea, "outfit_lotusclub_hero_bond_male_reg_v0"),
    (
        0x0123ec6c7dd78c92,
        "outfitset_lotustraining_hero_bond_training_male_reg_v0",
    ),
    (
        0x01250f72f39f3a34,
        "outfit_dahlia_desertexplorer_hero_bond_male_reg_v0",
    ),
    (0x0126a975ec177851, "firearm_instance_lightpistol_9mm_a"),
    (0x0126c3c7a2e30a2a, "throwable_instance_can_beer_a_open"),
    (0x0126e5fafe83a46e, "quest_item_orchid_idbracelet"),
    (0x01270df0120f0e82, "outfitset_lotusclub_hero_bond_male_reg"),
    (
        0x0128d52f5021fedd,
        "outfit_lotusendhub_hero_bond_nude_male_reg_v0",
    ),
    (0x0129723c5356b600, "throwable_instance_rose_wine_bottle_a"),
    (0x01299853645551d3, "quest_item_keycard_pepper_cctv"),
    (0x0129eba4ed987e3d, "outfit_dahlia_hero_bond_male_reg_v0"),
    (0x012b2cd3919dac8e, "throwable_instance_dahlia_ashtray"),
    (
        0x012bdda768f54bc3,
        "outfit_lotusclub_preclub_hero_bond_male_reg_v0",
    ),
    (
        0x012e349a9441fa39,
        "outfit_reward_midnight_recon_male_reg_v0",
    ),
    (
        0x012e3aeac203a3f0,
        "outfit_dahlia_sandy_hero_bond_male_reg_v0",
    ),
    (0x012e9140093cf86e, "outfit_lily_hero_bond_male_reg_v0"),
    (0x0130cc3b2c518831, "quest_item_magnolia_pass_vip_ellis"),
    (
        0x013117d0145e0958,
        "firearm_instance_boltactionrifle_military_a",
    ),
    (
        0x01311a182642c690,
        "outfitset_rose_hero_bond_limodriver_male_reg",
    ),
    (
        0x0131253386a6ec83,
        "outfit_ivy_nojacket_hero_bond_male_reg_v0",
    ),
    (
        0x0131e04f7c1a7c51,
        "outfit_reward_opsradiant_hero_bond_male_reg_v0",
    ),
    (
        0x013366c384fd19b6,
        "outfit_magnolia_hero_bond_evening_bowtie_glasses_male_reg_v0",
    ),
    (
        0x0134ac582c37e1cb,
        "outfit_bluebell_labcoat_hero_bond_male_reg_v1",
    ),
    (
        0x0136e032a0fb560f,
        "outfit_cocacolazz_skin3_hero_bond_male_reg_v0",
    ),
    (
        0x013811fc717844cc,
        "outfit_reward_greystandard_hero_bond_male_reg_v0",
    ),
    (
        0x01392f170e09bc74,
        "outfit_lotustraining_hero_bond_training_dusty_male_reg_v0",
    ),
    (0x013bd1f27cc907fa, "firearm_instance_ar_military_a"),
    (0x013c35f50b060aac, "throwable_instance_beer_bottle"),
    (
        0x013f40b3ad756f14,
        "firearm_instance_machinepistol_highrecoil_a",
    ),
    (0x01400a15903c9985, "gadget_instance_missilepen"),
    (
        0x0140c8c908128991,
        "firearm_instance_mp5_flashlight_attachment_clover",
    ),
    (0x0142df24ddf6819f, "firearm_instance_exotic_harpoon_a"),
    (
        0x014366c6064da8c2,
        "firearm_instance_lightpistol_9mm_biometric",
    ),
    (0x01453f3961fc0bb7, "gadget_instance_laser"),
    (0x0148c16ae716bae0, "quest_item_online_keycard_a"),
    (
        0x014a5aae3620ff8d,
        "outfit_reward_bluebell_hero_bond_male_reg_v0",
    ),
    (0x014b246142a6787e, "base_quest_item"),
    (0x014b8dbc79de05b9, "throwable_instance_poolball_07"),
    (
        0x014cca41b6e50d5e,
        "outfit_reward_burgerking_skin1_hero_bond_male_reg_v0",
    ),
    (
        0x014cf2832b403e3f,
        "throwable_instance_dhalia_wrench_bossfight",
    ),
    (
        0x014d7e789b2f4bb4,
        "outfit_lotustraining_hero_bond_basic_sweaty_male_reg_v0",
    ),
    (
        0x014ebcbd4fd117be,
        "outfit_lotustraining_hero_bond_apartment_male_reg_v0",
    ),
    (
        0x014f3dbe85ed346f,
        "outfit_magnolia_hero_bond_day_boatride_male_reg_v0",
    ),
    (
        0x01511a3524176e96,
        "outfit_magnolia_hero_bond_evening_nobowtie_glasses_collarup_male_reg_v0",
    ),
    (
        0x0152b4d17f089896,
        "outfit_rose_hero_bond_limodriver_planecargo_male_reg_v0",
    ),
    (0x0152f7b785ea55c1, "throwable_instance_wine_bottle_a_00"),
    (0x015304861e109a77, "firearm_instance_m4"),
    (0x015314707ae716bf, "gadget_instance_blastdevice"),
    (
        0x015343acce931070,
        "outfit_lotustraining_hero_bond_advance_sweaty_male_reg_v0",
    ),
    (0x0153b5c480f55401, "throwable_instance_limestonebrick"),
    (0x01549185cbf0f759, "quest_item_dahlia_cryptowallet"),
    (
        0x0155ba7d1deb0629,
        "outfit_rose_hero_bond_limodriver_freefall_nowatch_male_reg_v0",
    ),
    (
        0x01564531ab355c14,
        "outfit_reward_pepper_hero_bond_male_reg_v0",
    ),
    (0x0157abf0619ecb57, "quest_item_pepper_presspass"),
    (
        0x01580058d655f284,
        "outfit_clover_hero_bond_jacket_male_swap_balaclava",
    ),
    (0x01587beed983569a, "firearm_instance_ar_exotic_a"),
    (0x015c4e9d8d9caf11, "throwable_instance_dhalia_wrench"),
    (
        0x015e0c0be436dfac,
        "outfit_lotustraining_hero_bond_tshirtuntkd_male_reg_v0",
    ),
    (0x015e2da84660f7d9, "firearm_instance_burstpistol_3round_a"),
    (
        0x015e76e15e023458,
        "outfit_lotusclub_hero_bond_male_flirt_reg_v0",
    ),
    (0x015e8b410cc31743, "quest_item_clover_detonator"),
    (
        0x015edec02802bf83,
        "outfit_rose_hero_bond_limodriver_nohat_male_reg_v0",
    ),
    (
        0x0160ebc056ee8c1f,
        "outfitset_magnolia_hero_bond_day_boatride_male_reg",
    ),
    (
        0x016171198f74fe10,
        "outfit_dahlia_hero_bond_greenberet_male_reg_v0",
    ),
    (0x0161bb1b111faae2, "quest_item_pepper_camera"),
    (
        0x0164aa7c28f2c224,
        "outfit_clover_hero_bond_wet_male_reg_v3",
    ),
    (
        0x0165d99c4329a975,
        "outfitset_lotusmidhub_hero_bond_male_reg",
    ),
    (0x0167fe4ca97188d6, "quest_item_keycard_pepper_basementkey"),
    (
        0x01684b362c54c8f1,
        "outfit_magnolia_hero_bond_day_lorcasecondmeet_male_reg_v0",
    ),
    (
        0x016886a4b599391c,
        "firearm_instance_lightpistol_9mm_nonelethal",
    ),
    (
        0x0168a2fbe618bdea,
        "outfit_lotusstarthub_hero_bond_male_reg_v0",
    ),
    (
        0x0169b0e23393f0ae,
        "outfit_reward_operationriviera_hero_bond_male_reg_v0",
    ),
    (
        0x0169b493075083f2,
        "outfit_reward_obsidiangold_hero_bond_male_reg_v0",
    ),
    (
        0x016a44ac4e5c4f53,
        "firearm_instance_servicepistol_silenced",
    ),
    (0x016afbf45fcaad34, "quest_item_orchid_hr_phone"),
    (0x016bcb9dccb1da34, "outfitset_global_hero_bond_male_reg"),
    (
        0x016d12d89a0a658e,
        "firearm_instance_assaultrifle_military_nonlethal",
    ),
    (
        0x016e20c0185ae38e,
        "outfit_reward_silent_line_hero_bond_male_reg_v0",
    ),
    (
        0x016ec086ac71f441,
        "outfit_reward_golden_anchor_hero_bond_male_reg_v0",
    ),
    (
        0x016f9cfc376affed,
        "firearm_instance_smg_fastfire_weaponlocked",
    ),
    (0x01702fe09fea3596, "firearm_instance_taser"),
    (0x0171720de90112b0, "throwable_rock_bossfight"),
    (0x0171bda22bee22e4, "helper_throwable_impulse"),
    (
        0x01735f33ddb3fbd8,
        "firearm_instance_shotgun_pumpaction_a_redroom",
    ),
    (0x017560a6c10e0629, "quest_item_dahlia_moneystack_small"),
    (0x0176085107f723b7, "outfit_bluebell_hero_bond_male_reg_v0"),
    (
        0x01767e07922f3005,
        "outfit_clover_hero_bond_underwater_male_reg_v0",
    ),
    (0x017803e5c8c75f33, "quest_item_rose_staffbadge"),
    (0x01787f48426f74b4, "throwable_instance_rose_iron"),
    (
        0x0178a91873941ea3,
        "outfit_reward_lotustraining_hero_bond_training_male_reg_v0",
    ),
    (0x017cde25e80c54db, "quest_item_orchid_officekey"),
    (
        0x017ceca30078eff6,
        "outfit_reward_hero_bond_lechiffre_tux_black_male_reg_v0",
    ),
    (0x017d8bd5b237b333, "firearm_instance_handcannon_assassin"),
    (0x017edb0cff082e32, "quest_item_magnolia_minibar_keys"),
    (0x017f8cf052350c66, "quest_item_bluebell_lastfloorkeycard"),
    (
        0x01803edaaf18c4e4,
        "outfit_lotusclub_hero_bond_male_noglasses_reg_v0",
    ),
    (0x0182a15783338b5b, "firearm_instance_waltherppk"),
    (
        0x0182df9aa31261b6,
        "outfit_reward_gentlemanoperator_hero_bond_male_reg_v0",
    ),
    (0x0183062672b1c727, "quest_item_keycard_pepper_workshop"),
    (
        0x01832517039a566e,
        "outfit_clover_hero_bond_wet_male_reg_v4",
    ),
    (0x01833561121578c4, "firearm_instance_shotgun_compact_a"),
    (0x018453f08febb5fd, "outfitset_bluebell_hero_bond_male_reg"),
    (
        0x018461b3414bcc2a,
        "outfit_magnolia_hero_bond_evening_nobowtie_noglasses_male_reg_v0",
    ),
    (
        0x018578d00d607bbe,
        "outfit_reward_hero_bond_gilded_tux_black_male_reg_v0",
    ),
    (
        0x01863000fab156ed,
        "outfit_magnolia_hero_bond_day_noglasses_male_reg_v0",
    ),
    (
        0x0186caa7981b7106,
        "outfit_lotustraining_hero_bond_training_rain_male_reg_v0",
    ),
    (0x01880d06ab96a3a6, "throwable_instance_poolball_08"),
    (
        0x0188bd158f8ee105,
        "outfit_lotustraining_hero_bond_advance_decalsmap_male_reg_v0",
    ),
    (
        0x018a9509f9e1193a,
        "outfit_dahlia_crocpit_hero_bond_male_reg_v0",
    ),
    (0x018c5357730394ac, "throwable_instance_poolball_14"),
    (
        0x018c90273080f785,
        "firearm_instance_smg_military_nonlethal",
    ),
    (
        0x018cbe81d8fd3884,
        "outfit_clover_hero_bond_wet_male_reg_v0",
    ),
    (
        0x018ccf612932771f,
        "outfit_magnolia_hero_bond_evening_openjacket_muddy_male_reg_v0",
    ),
    (0x018dcb210a8b048b, "firearm_instance_shotgun_sawnoff_a"),
    (
        0x018e09b36704571b,
        "outfit_orchid_hero_bond_disguise_male_reg_v0",
    ),
    (
        0x018e3c1596df51c4,
        "outfit_orchid_hero_bond_cpr_male_reg_v0",
    ),
    (
        0x018e424d7c2bda82,
        "outfit_reward_resplendent_death_male_reg_v0",
    ),
    (
        0x018e6b4d84abfc22,
        "outfit_magnolia_hero_bond_evening_openjacket_dirty_blood_male_reg_v0",
    ),
    (
        0x018ffce3c7612ac3,
        "outfit_lotusendhub_hero_bond_male_reg_v0",
    ),
    (
        0x01902b2de92ba41a,
        "outfit_rose_hero_bond_limodriver_male_reg_v0",
    ),
    (
        0x019158746a2aa96b,
        "outfit_magnolia_hero_bond_evening_openjacket_male_reg_v0",
    ),
    (
        0x019333c3e0996d41,
        "outfitset_magnolia_hero_bond_day_boatride_male_reg",
    ),
    (
        0x01938f40f162f42a,
        "outfitset_lotustraining_hero_bond_apartment_male_reg_v0",
    ),
    (
        0x01945f6d6e631c89,
        "outfit_reward_cocacolazz_skin5_male_reg_v0",
    ),
    (
        0x019516189a1a6f25,
        "outfitset_lotusendhub_hero_bond_male_nude_reg",
    ),
    (0x01974501a89fbedf, "quest_item_dahlia_photographs"),
    (
        0x0197adda580945a1,
        "outfit_bluebell_labcoat_hero_bond_male_reg_v0",
    ),
    (0x0198799a3cc4e437, "firearm_instance_waltherppk_agentfocus"),
    (0x01988d661adf3bce, "firearm_instance_servicepistol_a"),
    (0x019973508a5e327b, "firearm_instance_qpistol_silenced"),
    (0x019a50d878bf0845, "throwable_instance_rose_bowl"),
    (0x019ad5ab1baaf402, "quest_item_rose_staff_firstfloor_key"),
    (0x019bef3ffd77cad4, "throwable_instance_dhalia_hammer"),
    (0x019cf34a2c59c76f, "gadget_instance_hack"),
    (
        0x019d89744a38f59b,
        "outfit_clover_hero_bond_wet_male_reg_v1",
    ),
    (
        0x019dacff00b42710,
        "outfit_lotusmidhub_qwatch_hero_bond_male_reg_v0",
    ),
    (0x019ecb9e8a3441f8, "outfit_buttercup_hero_bond_male_reg_v0"),
    (0x019efbbea2337936, "throwable_rock"),
    (
        0x019fd163c073dfe4,
        "throwable_instance_lotus_napkindispenser",
    ),
    (
        0x019fd4f2fc723394,
        "outfit_reward_magnolia_hero_bond_day_glasses_male_reg_v0",
    ),
    (0x019fd5fc5c9112e1, "item_setpiece_lighter"),
    (
        0x01a03e16b1edb522,
        "firearm_instance_handcannon_assassin_nolaser",
    ),
    (0x01a05c4febd7b301, "throwable_instance_vase"),
    (
        0x01a17ecf31290483,
        "firearm_instance_smg_fastfire_flashlight",
    ),
    (0x01a2ecdcf28f251a, "quest_item_magnolia_yogastoragekey"),
    (
        0x01a3bc3b20d24b3b,
        "outfit_ivy_nojacket_underwater_hero_bond_male_reg_v0",
    ),
    (
        0x01a3fd9bb072f0c2,
        "outfit_rose_hero_bond_limodriver_nohatgloves_flathair_male_reg_v0",
    ),
    (0x01a81bf2c62f0e98, "throwable_instance_rose_book"),
    (
        0x01a9c970da368e81,
        "outfit_reward_newrose_hero_bond_male_reg_v0",
    ),
    (0x01aa1607bf70be68, "throwable_instance_poolball_12"),
    (0x01acb1ab168d7a1e, "quest_item_online_datadisk_b"),
    (
        0x01ae9f84404a4aae,
        "outfitset_rose_hero_bond_limodriver_male_reg",
    ),
    (
        0x01b13f8b4a47c4f7,
        "firearm_instance_smg_fastfire_wl_flashlight",
    ),
    (0x01b1bee6673da413, "outfit_pepper_hero_bond_male_reg_v0"),
    (
        0x01b25361611439be,
        "outfit_lotustraining_hero_bond_training_dirty_male_reg_v0",
    ),
    (
        0x01b4cf7d74cf3861,
        "outfit_reward_hero_bond_tux_purple_male_reg_v0",
    ),
    (
        0x01b5b5fddc3c38ef,
        "outfit_reward_clover_hero_bond_wet_male_reg_v3",
    ),
    (0x01b5c750d0b4b222, "quest_item_online_hackablephone_a"),
    (0x01b5dd59893586a3, "firearm_instance_base"),
    (0x01b60d02cf051c1e, "throwable_instance_rose_fryingpan"),
    (
        0x01b67ac2688dd459,
        "firearm_instance_ar_military_a_bossfight_noturret",
    ),
    (
        0x01b872a373fe4898,
        "outfitset_lotusendhub_hero_bond_male_nude_reg",
    ),
    (0x01ba24e28342ea32, "gadget_instance_smokepellets"),
    (
        0x01bb61fbcd50b5e6,
        "outfit_magnolia_hero_bond_evening_nobowtie_glasses_male_reg_v0",
    ),
    (
        0x01bc3602350b4210,
        "outfit_clover_hero_bond_jacket_male_reg_v1",
    ),
    (
        0x01bca1b9259f6ded,
        "outfit_lotus_hero_bond_apartment_v2_male_reg_v0",
    ),
    (0x01bd00b144b74ac0, "firearm_instance_shotgun_template"),
    (0x01bd2a3500c7b556, "throwable_instance_poolball_09"),
    (
        0x01bda0db087dd7ca,
        "outfit_reward_dahlia_hero_bond_male_reg_v0",
    ),
    (
        0x01bdb11d1bff5a73,
        "outfit_reward_burgerking_skin2_hero_bond_male_reg_v0",
    ),
    (0x01be2c45aa55200d, "firearm_instance_qpistol"),
    (
        0x01c185f3b50c4922,
        "outfit_magnolia_hero_bond_day_glasses_male_reg_v0",
    ),
    (
        0x01c1f4afcbabf31a,
        "outfit_lotustraining_hero_bond_training_jacket_boatride_male_reg_v0",
    ),
    (0x01c28e735a2283a0, "firearm_instance_smg_silenced_a"),
    (0x01c315fc8c1aef95, "gadget_instance_dartgun"),
    (
        0x01c409e40d883f3c,
        "outfit_lotustraining_hero_bond_training_male_reg_v0",
    ),
    (0x01c6540cbb2f98e4, "outfit_poppy_hero_bond_male_reg_v0"),
    (
        0x01c705308773aed6,
        "outfit_rose_hero_bond_limodriver_jacketopen_male_reg_v0",
    ),
    (
        0x01c9615b49a2d2cb,
        "firearm_instance_marksmanrifle_military_bossfight_exodamien",
    ),
    (
        0x01ca439b6a6cdbda,
        "quest_item_keycard_pepper_gardenexitdoor",
    ),
    (0x01ca5307861933fe, "throwable_instance_sign_a"),
    (
        0x01caf5907fc35d42,
        "outfit_lotus_hero_bond_apartment_v1_male_reg_v0",
    ),
    (
        0x01cb05ce7e101f19,
        "outfit_magnolia_hero_bond_evening_openjacket_zipline_male_reg_v0",
    ),
    (
        0x01cb455a58c067eb,
        "outfit_magnolia_hero_bond_evening_openjacket_dirty_male_reg_v0",
    ),
    (0x01cd79b9626d8311, "outfit_iris_hero_bond_male_reg_v0"),
    (0x01cd94be8f161655, "throwable_instance_base"),
    (
        0x01ce5b1d8bd2ed06,
        "outfit_reward_orchid_hero_bond_disguise_male_reg_v0",
    ),
    (
        0x01ce6babed9901b9,
        "outfitset_clover_hero_bond_wet_male_reg",
    ),
    (
        0x01cf263f117ab2fd,
        "firearm_instance_ar_military_a_airstrip",
    ),
    (0x01cf85e526bd65bb, "quest_item_keycard_rose_205"),
    (0x01cf9c60d5f345d1, "outfit_daisy_hero_bond_male_reg_v0"),
    (0x01d0facc1195921c, "outfitset_dahlia_hero_bond_male_reg"),
    (0x01d15ec209b52ad9, "throwable_instance_mug_a"),
    (0x01d38dacce6d9fe8, "gadget_instance_base"),
    (
        0x01d3a1dbae38e042,
        "outfit_clover_hero_bond_wet_noearpiece_male_reg_v0",
    ),
    (
        0x01d3e5c9c64fa103,
        "outfit_reward_hero_bond_jungle_outfit_male_reg_v0",
    ),
    (
        0x01d4ceb32f01ef25,
        "outfit_reward_redroom_hero_bond_male_reg_v0",
    ),
    (
        0x01d4ee025842a095,
        "outfit_magnolia_hero_bond_day_takingamoment_male_reg_v0",
    ),
    (0x01d57d1eb03f71c3, "throwable_instance_keyboard"),
    (
        0x01d73da578c4f423,
        "firearm_instance_lightpistol_socomsilenced_a",
    ),
    (
        0x01d81c84154f8edd,
        "outfit_lotustraining_hero_bond_classroom_male_reg_v0",
    ),
    (
        0x01d8f40658c6ace9,
        "outfit_lotusclub_hero_bond_male_flirt_reg_v1",
    ),
    (
        0x01d9c09416e7b5fc,
        "outfitset_clover_hero_bond_wet_male_reg",
    ),
    (0x01da5b271ca671ed, "throwable_instance_sodacan"),
    (0x01da8c95e3b861f6, "quest_item_orchid_safekey"),
    (
        0x01dacf25928ab80a,
        "outfitset_lotustraining_hero_bond_apartment_male_reg_v0",
    ),
    (
        0x01dbef0a20114979,
        "outfit_rose_hero_bond_limodriver_damaged_male_reg_v0",
    ),
    (
        0x01dbfce74fc2e8e5,
        "throwable_instance_rose_hand_weight_15kg",
    ),
    (0x01dc3790d6affebd, "firearm_instance_smg_fastfire_a"),
    (
        0x01dcde52d9e7fe2b,
        "outfit_reward_silent_anchor_hero_bond_male_reg_v0",
    ),
    (
        0x01dda10acd0d0407,
        "outfit_lotusmidhub_hero_bond_male_reg_v0",
    ),
    (
        0x01de0ff7f42ff683,
        "outfit_lotustraining_hero_bond_shootingrange_male_reg_v0",
    ),
    (
        0x01df27fb36b341e1,
        "firearm_instance_ar_military_a_bossfight",
    ),
    (0x01e011d9abfe4aab, "firearm_instance_revolver_6shot_a"),
    (
        0x01e02dd1c82dcbea,
        "firearm_instance_lightpistol_9mm_flashlight",
    ),
    (0x01e0b3ffbc9b23d6, "outfitset_dahlia_hero_bond_male_reg"),
    (
        0x01e0d1dd362789d1,
        "outfit_rose_hero_bond_staff_male_reg_v0",
    ),
    (
        0x01e0efb43c5ec79f,
        "outfit_orchid_hero_bond_jacket_male_reg_v0",
    ),
    (
        0x01e1f84b1636a2bf,
        "outfit_lotustraining_hero_bond_polygraph_male_reg_v0",
    ),
    (
        0x01e55985e0a2acda,
        "outfit_rose_hero_bond_limodriver_freefall_male_reg_v0",
    ),
    (0x01e5946f888d7ce3, "quest_item_clover_hostagekey"),
    (
        0x01e5f47a24024d80,
        "throwable_instance_limestonebrick_bossfight",
    ),
    (
        0x01e613b55e709c05,
        "outfit_lotustraining_hero_bond_advance_male_reg_v0",
    ),
    (0x01e675e96a50b36c, "outfit_onduty_hero_bond_male_reg_v0"),
    (
        0x01e75d6d9b622200,
        "outfit_magnolia_hero_bond_evening_openjacket_dirty_greenwaydeath_male_reg_v0",
    ),
    (0x01e7edcf4ca78a61, "firearm_instance_shotgun_semiauto_a"),
    (
        0x01e8a5178f6b370f,
        "outfit_reward_day_of_the_dead_hero_bond_male_reg_v0",
    ),
    (0x01e8c07a7f03f995, "throwable_coffeecup"),
    (0x01e8f7992ab4e8f5, "outfitset_bluebell_hero_bond_male_reg"),
    (
        0x01e907c0b8ab8608,
        "throwable_instance_gadgetresource_powertoolbattery",
    ),
    (
        0x01e973eb1d516063,
        "outfit_orchid_hero_bond_divingsuit_mask_noflippers_male_reg_v0",
    ),
    (0x01ea72942e769a14, "throwable_instance_dahlia_beerbottle"),
    (
        0x01eb946c9e63ea9c,
        "outfit_orchid_hero_bond_divingsuit_male_reg_v0",
    ),
    (
        0x01ec1310d1ffd49a,
        "outfit_rose_hero_bond_limodriver_hat_nogloves_male_reg_v0",
    ),
    (
        0x01edaef16ef37438,
        "outfit_rose_hero_bond_limodriver_airfield_male_reg_v0",
    ),
    (
        0x01edcdd3f7d4b523,
        "outfit_lotustraining_hero_bond_training_jacket_male_reg_v0",
    ),
    (
        0x01eeae3efdbb8a21,
        "firearm_instance_shotgun_semiauto_flashlight",
    ),
    (
        0x01eedf3c0854993e,
        "outfit_clover_hero_bond_jacket_male_swap_v2",
    ),
    (0x01f1305345332b92, "quest_item_lotus_basement_keys"),
    (
        0x01f2c800bbd2507d,
        "quest_item_keycard_iris_qlab_gadgettesting",
    ),
    (
        0x01f2e4d909014e14,
        "outfit_reward_ivy_hero_bond_male_reg_v0",
    ),
    (0x01f3750167704cbc, "throwable_instance_rose_wine_glass"),
    (0x01f389ffb543baa7, "throwable_instance_rose_plate"),
    (
        0x01f4d0f2bbf39b92,
        "outfit_reward_sunflower_hero_bond_male_reg_v0",
    ),
    (
        0x01f5466f8377b1b3,
        "firearm_instance_shotgun_compact_a_exodamien",
    ),
    (0x01f57476e0d65f22, "outfitset_global_hero_bond_male_reg"),
    (0x01f59a0e72315c02, "firearm_instance_shotgun_pumpaction_a"),
    (
        0x01f5d65a1232f9f3,
        "firearm_instance_marksmanrifle_military_a",
    ),
    (0x01f6196cfa8238e5, "quest_item_bluebell_rodgerkeycard"),
    (
        0x01f72280cb219156,
        "throwable_instance_dahlia_beerbottle_nodaze",
    ),
    (
        0x01f8bc5ec7bbc852,
        "outfit_reward_nsw2exclusive_hero_bond_male_reg_v0",
    ),
    (0x01fa001268e38d7a, "outfit_clover_hero_bond_male_reg_v0"),
    (
        0x01fd311248bef047,
        "outfitset_lotusclub_pre_hero_bond_male_reg",
    ),
    (
        0x01fdf05e4375462a,
        "firearm_instance_waltherppk_flashlight_attachment_assasinbossfight",
    ),
    (0x01fea85cd650c170, "throwable_instance_lotus_waterbottle"),
    (0x01ff1873bfc6a4ab, "outfitset_lotusclub_hero_bond_male_reg"),
    (0x01ff28bac5058623, "quest_instance_pepper_invitation"),
    (
        0x01ff6d8b3ae25ba5,
        "outfit_reward_noname_hero_bond_male_reg_v0",
    ),
];

/// The template name of a runtime resource id.
pub fn template_name(id: u64) -> Option<&'static str> {
    NAMES
        .binary_search_by_key(&id, |(key, _)| *key)
        .ok()
        .and_then(|at| NAMES.get(at))
        .map(|(_, name)| *name)
}
