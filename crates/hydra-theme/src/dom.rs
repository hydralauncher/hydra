//! A virtual copy of the Electron app's DOM: the elements theme CSS
//! targets, nested as the Electron app nests them, so descendant and child
//! selectors match as they would in Chromium.
//!
//! Elements the native UI draws carry a slot name (`@name` below); the
//! cascade computes their styles and the UI asks for them by that name
//! ([`slots`]). The other elements are there for ancestry only.
//!
//! The skeleton is an indented outline: one element per line as
//! `tag#id.class.class`, an optional `@slot`, and optional
//! `+focus:class` (a class the element has only while focused, like
//! `text-field-container__text-field--focused`). Repeated items (cards,
//! list rows) appear once.

/// The skeleton, as the Electron app renders it on Windows
/// (`title-bar--windows`) or elsewhere.
fn outline() -> String {
    let platform = if cfg!(windows) {
        ".title-bar--windows"
    } else if cfg!(target_os = "macos") {
        ".title-bar--darwin"
    } else {
        ""
    };
    OUTLINE.replace("{title-bar-platform}", platform)
}

const OUTLINE: &str = r#"
html @html
 body @body
  div#root @root
   header.title-bar{title-bar-platform} @title-bar
    div.title-bar__brand
     h4 @title-bar-title
     button.title-bar__version @title-bar-version
    div.navigation-arrows.title-bar__navigation
     button.navigation-arrows__button @title-bar-arrow
    div.title-bar__search
     div.title-bar-search.header__search +focus:title-bar-search--focused +focus:header__search--focused @title-bar-search
      input.title-bar-search__input.header__search-input @title-bar-search-input
    button.title-bar__big-picture @title-bar-big-picture
   div.toast @toast
    div.toast__content
     div.toast__message-container
      div
       span @toast-title
       button.toast__close-button @toast-close
     p @toast-message
    progress.toast__progress @toast-progress
   main @main
    aside.sidebar @sidebar
     div.sidebar__container @sidebar-container
      div.sidebar-profile @sidebar-profile
       button.sidebar-profile__button @sidebar-profile-button
        div.sidebar-profile__button-content
         span.sidebar-profile__avatar
          div.profile-avatar @sidebar-avatar
         div.sidebar-profile__button-information @sidebar-profile-info
          p.sidebar-profile__button-title @sidebar-profile-title
          div.sidebar-profile__button-game-running-title
           small @sidebar-profile-subtitle
       div.sidebar-profile__dropdown @profile-menu
        button.sidebar-profile__dropdown-item @profile-menu-item
        button.sidebar-profile__dropdown-item.sidebar-profile__dropdown-item--danger @profile-menu-item-danger
        div.sidebar-profile__dropdown-separator @profile-menu-separator
      div.sidebar__content @sidebar-content
       section.sidebar__section
        ul.sidebar__menu
         li.sidebar__menu-item @sidebar-menu-item
          button.sidebar__menu-item-button @sidebar-menu-item-button
           svg.octicon @sidebar-menu-item-icon
           span @sidebar-menu-item-label
         li.sidebar__menu-item.sidebar__menu-item--active @sidebar-menu-item-active
          button.sidebar__menu-item-button @sidebar-menu-item-active-button
           svg.octicon @sidebar-menu-item-active-icon
           span @sidebar-menu-item-active-label
       section.sidebar__section.sidebar__section--games
        div.sidebar__search-row @sidebar-search-row
         div.text-field-container @sidebar-search-field
          div.text-field-container__text-field-wrapper
           div.text-field-container__text-field.text-field-container__text-field--dark +focus:text-field-container__text-field--focused @sidebar-search
            input.text-field-container__text-field-input @sidebar-search-input
         button.sidebar__play-button @sidebar-play-button
         button.sidebar__play-button.sidebar__play-button--active @sidebar-play-button-active
         button.sidebar__add-button.sidebar-filter-menu__trigger @sidebar-add-button
        div.sidebar__game-list
         div.sidebar__game-list-scroll @sidebar-game-list
          div
           div
            li.sidebar__menu-item @sidebar-game
             button.sidebar__menu-item-button @sidebar-game-button
              span.sidebar__game-icon-container
               img.sidebar__game-icon @sidebar-game-icon
              span.sidebar__menu-item-button-label @sidebar-game-label
              span.sidebar__game-badge @sidebar-game-badge
            li.sidebar__menu-item.sidebar__menu-item--active @sidebar-game-active
             button.sidebar__menu-item-button @sidebar-game-active-button
              span.sidebar__game-icon-container
               img.sidebar__game-icon
              span.sidebar__menu-item-button-label @sidebar-game-active-label
     button.sidebar__handle @sidebar-handle
    article.container @container
     section#scrollableDiv.container__content @content
      h2 @content-h2
      h3 @content-h3
      p @content-p
      small @content-small
      a.link @content-link
      button.button.button--primary @button-primary
      button.button.button--outline @button-outline
      button.button.button--dark @button-dark
      button.button.button--danger @button-danger
      div.text-field-container
       label @text-field-label
       div.text-field-container__text-field-wrapper
        div.text-field-container__text-field.text-field-container__text-field--primary +focus:text-field-container__text-field--focused @text-field-primary
         input.text-field-container__text-field-input @text-field-primary-input
         input.text-field-container__text-field-input.text-field-container__text-field-input--read-only @text-field-primary-input-read-only
      div.text-field-container
       div.text-field-container__text-field-wrapper
        div.text-field-container__text-field.text-field-container__text-field--dark +focus:text-field-container__text-field--focused @text-field-dark
         input.text-field-container__text-field-input @text-field-dark-input
         input.text-field-container__text-field-input.text-field-container__text-field-input--read-only @text-field-dark-input-read-only
      div.checkbox-field
       div.checkbox-field__checkbox @checkbox
        input.checkbox-field__input
       label.checkbox-field__label @checkbox-label
      div.checkbox-field
       div.checkbox-field__checkbox.checked @checkbox-checked
        input.checkbox-field__input [data-checked]
        span.checkbox-field__icon.checked @checkbox-checked-icon
      div.select-field__container
       label.select-field__label
       div.select-field.select-field--primary +focus:select-field--focused @select-field
        select.select-field__option @select-field-option
      div.badge @badge
      section.home__content @home
       button.hero @hero
        video.hero__media @hero-media
       section.home__header @home-header
        ul.home__buttons-list @home-buttons-list
         li
          button.button.button--primary @home-category-active
          button.button.button--outline @home-category
           div.home__icon-wrapper @home-icon-wrapper
        button.button.button--outline @home-surprise
       h2.home__title @home-title
        div.home__title-icon @home-title-icon
       section.home__cards @home-cards
        button.game-card @game-card
         div.game-card__backdrop @game-card-backdrop
          img.game-card__cover
          div.game-card__content @game-card-content
           div.game-card__title-container @game-card-title-container
            p.game-card__title @game-card-title
           ul.game-card__download-options @game-card-sources
            li
             div.badge @game-card-badge
           div.game-card__specifics @game-card-specifics
            div.game-card__specifics-item @game-card-specifics-item
      section.library__content @library
       div.library__page-header @library-header
        div.library__toolbar @library-toolbar
        div.library__actions
         button.library__action @library-action
       div.library__games-scroll @library-games
        div
         button.library-game-card__wrapper @library-card
          div.library-game-card__overlay @library-card-overlay
           div.library-game-card__top-section
            div.library-game-card__top-left
             div.library-game-card__playtime @library-card-playtime
          img.library-game-card__game-image @library-card-image
         div.library-game-card-large @library-card-large
          div.library-game-card-large__overlay @library-card-large-overlay
           div.library-game-card-large__info-bar @library-card-large-info
      div.catalogue @catalogue
       div.catalogue__header
        div.catalogue__header-row
         div.catalogue__header-summary
          span.catalogue__result-count @catalogue-result-count
          small.catalogue__filters-hint @catalogue-filters-hint
         div.catalogue__sort-inline
          span.catalogue__sort-label @catalogue-sort-label
        div.catalogue__header-row.catalogue__header-row--filters
         div.catalogue__filters-wrapper
          ul.catalogue__filters-list @catalogue-filters-list
           li
            div.filter-item @filter-item
             div.filter-item__orb @filter-item-orb
             span.filter-item__label @filter-item-label
             button.filter-item__remove-button @filter-item-remove
       div.catalogue__content @catalogue-content
        div.catalogue__games-container @catalogue-games
         article.game-item @game-item
          a.link.game-item__content-link
           div.game-item__cover-wrapper @game-item-cover-wrapper
            img.game-item__cover @game-item-cover
            div.game-item__cover-placeholder
           div.game-item__details @game-item-details
            span @game-item-title
            span.game-item__genres @game-item-genres
            div.game-item__repackers
             div.badge @game-item-badge
          button.game-item__plus-wrapper @game-item-plus
         div.catalogue__pagination-container
          div.pagination
           button.button.button--outline.pagination__button @pagination-button
           button.button.button--primary.pagination__button @pagination-button-active
        div.catalogue__filters-container @catalogue-filters
         div.catalogue__filters-sections
          div.catalogue-mode-toggle @catalogue-mode-toggle
           button.catalogue-mode-toggle__option @catalogue-mode-option
           button.catalogue-mode-toggle__option.catalogue-mode-toggle__option--active @catalogue-mode-option-active
          div.filter-section @filter-section
           button.filter-section__button @filter-section-button
            div.filter-section__header
             div.filter-section__orb @filter-section-orb
             h3.filter-section__title @filter-section-title
             span.filter-section__header-count @filter-section-header-count
           div.filter-section__content @filter-section-content
            div.filter-section__content-inner @filter-section-content-inner
             span.filter-section__count @filter-section-count
             div.text-field-container.filter-section__search @filter-section-search
             div.filter-section__item @filter-section-item
              div.checkbox-field
               div.checkbox-field__checkbox @filter-checkbox
               div.checkbox-field__checkbox.checked @filter-checkbox-checked
                input.checkbox-field__input [data-checked]
             div.release-year-section
              div.release-year-section__labels @release-year-labels
              div.release-year-section__track @release-year-track
              input.release-year-section__range @release-year-range
      div.game-details__wrapper
       section.game-details__container @game-details
        button.button.button--outline.game-details__randomizer-button @randomizer-button
        div.game-details__hero @game-details-hero
         img.game-details__hero-image
         div.game-details__hero-logo-backdrop
          div.game-details__hero-content
           div.game-details__hero-buttons.game-details__hero-buttons--right
            button.game-details__edit-custom-game-button @edit-custom-game-button
            button.game-details__cloud-sync-button @game-details-cloud-sync
          div.game-details__hero-panel
           div.hero-panel__container
            div.hero-panel @hero-panel
             div.hero-panel__content @hero-panel-content
              p @hero-panel-text
             div.hero-panel__actions
              div.hero-panel-actions__container
               button.button.button--outline.hero-panel-actions__action @hero-panel-action-first
               div.hero-panel-actions__separator @hero-panel-actions-separator
               button.button.button--outline.hero-panel-actions__action @hero-panel-action
             progress.hero-panel__progress-bar @hero-panel-progress
        div.game-details__description-container @game-details-description-container
         div.game-details__description-content @game-details-description-content
          div.description-header @description-header
           section.description-header__info @description-header-info
            p @description-header-text
          div.gallery-slider__container @gallery-slider
           div.gallery-slider__viewport @gallery-viewport
            div.gallery-slider__container-inner
             div.gallery-slider__slide
              div.gallery-slider__image-slide
               button.gallery-slider__media-button
                img.gallery-slider__media @gallery-media
            button.gallery-slider__button.gallery-slider__button--left @gallery-button-left
            button.gallery-slider__button.gallery-slider__button--right @gallery-button-right
           div.gallery-slider__preview
            button.gallery-slider__preview-button @gallery-preview-button
             img.gallery-slider__preview-image @gallery-preview-image
            button.gallery-slider__preview-button.gallery-slider__preview-button--active @gallery-preview-button-active
             img.gallery-slider__preview-image @gallery-preview-image-active
          h2.game-details__description-title @game-details-description-title
          div.game-details__description @game-details-description
          button.game-details__description-toggle @description-toggle
          div.game-details__reviews-section @reviews-section
           div.game-details__reviews-list-header
            div.game-details__reviews-title-group
             h3.game-details__reviews-title @reviews-title
             span.game-details__reviews-badge @reviews-badge
           div.review-sort-options__container
            div.review-sort-options__options
             button.review-sort-options__option @review-sort-option
             button.review-sort-options__option.active @review-sort-option-active
           div.game-details__reviews-container
            div.game-details__review-thread
             div.game-details__review-item @review-item
              div.game-details__review-header
               div.game-details__review-header-top
                div.game-details__review-user
                 div.game-details__review-user-info
                  div.game-details__review-name-row
                   button.game-details__review-display-name.game-details__review-display-name--clickable @review-display-name
                  div.game-details__review-meta-row
                   div.game-details__review-meta-left
                    div.game-details__review-score-stars @review-score-stars
                    div.game-details__review-playtime @review-playtime
                div.game-details__review-date @review-date
              div
               div.game-details__review-content @review-content
              div.game-details__review-actions @review-actions
               div.game-details__review-actions-left
                div.game-details__review-votes
                 button.game-details__vote-button.game-details__vote-button--upvote @vote-button
                 button.game-details__vote-button.game-details__vote-button--upvote.game-details__vote-button--active @vote-button-active
         aside.content-sidebar @content-sidebar
          div.sidebar-section @sidebar-section
           div.sidebar-section__header @sidebar-section-header
            span.sidebar-section__button @sidebar-section-button
             span @sidebar-section-title
           div.sidebar-section__content @sidebar-section-content
            div.sidebar-section__body
             ul.list
              button.subscription-required-button @subscription-required-button
              li
               a.link.list__item @achievement-list-item
                img.list__item-image @achievement-list-image
                div
                 p @achievement-list-name
                 small @achievement-list-time
              li
               a.link.list__item
                img.list__item-image.list__item-image--locked @achievement-list-image-locked
             div.stats__section @stats-section
              div.stats__category @stats-category
               p.stats__category-title @stats-category-title
               p @stats-category-value
             ul.how-long-to-beat__categories-list
              li.how-long-to-beat__category @hltb-category
               p.how-long-to-beat__category-label.how-long-to-beat__category-label--bold @hltb-category-label-bold
               p.how-long-to-beat__category-label @hltb-category-label
             div.requirement__button-container
              button.button.button--primary.requirement__button @requirement-button-active
              button.button.button--outline.requirement__button @requirement-button
             div.requirement__details @requirement-details
      section.settings__container @settings
       div.settings__content @settings-content
        aside.settings__sidebar @settings-sidebar
         button.settings__sidebar-button @settings-sidebar-button
          span.settings__sidebar-button-label @settings-sidebar-button-label
         div.settings__sidebar-group @settings-sidebar-group
          div.settings__sidebar-divider @settings-sidebar-divider
          span.settings__sidebar-group-label @settings-sidebar-group-label
         button.settings__sidebar-button.settings__sidebar-button--active @settings-sidebar-button-active
          span.settings__sidebar-button-label @settings-sidebar-button-active-label
        div.settings__panel @settings-panel
         h2 @settings-title
         div.settings-context-panel
          div.settings-context-panel__group @settings-group
           h3 @settings-group-title
           div @settings-group-row-first
           div @settings-group-row
           div.checkbox-field @settings-group-checkbox
           div.select-field__container @settings-group-field
           div.settings-appearance
            div.settings-appearance__themes @theme-list
             div.theme-card @theme-card
              div.theme-card__header
               div.theme-card__header__title @theme-card-title
              p.theme-card__author @theme-card-author
               button.theme-card__author__name @theme-card-author-name
             div.theme-card.theme-card--active @theme-card-active
              div.theme-card__header
               div.theme-card__header__title @theme-card-active-title
          ul.settings-download-sources__list
           li.settings-download-sources__item @download-source
            div.settings-download-sources__item-header
             h2 @download-source-title
            button.settings-download-sources__navigate-button @download-source-navigate
             small @download-source-navigate-label
      div.shop @shop
       div.shop__bar @shop-bar
        div.shop__tabs @shop-tabs
         button.shop__tab @shop-tab
          span.shop__tab-label @shop-tab-label
         button.shop__tab.shop__tab--active @shop-tab-active
        label.shop__search @shop-search
        div.shop__balance @shop-balance
       div.shop__rail-wrapper
        div.shop__rail @shop-rail
         button.shop__chip @shop-chip
         button.shop__chip.shop__chip--active @shop-chip-active
       section.shop__collection @shop-collection
        header.shop__collection-header @shop-collection-header
         h2.shop__collection-title @shop-collection-title
         span.shop__collection-author @shop-collection-author
        div.shop__collection-body
         div.shop__carousel @shop-carousel
          button.shop__item @shop-item
           span.shop__item-art @shop-item-art
            span.shop__tag.shop__tag--new @shop-tag
           span.shop__item-meta @shop-item-meta
            span.shop__price @shop-price
       div.shop__empty @shop-empty
      div.notifications @notifications
       div.notifications__header
        div.notifications__filter-tabs
         div.notifications__tab-wrapper
          button.notifications__tab @notifications-tab
         div.notifications__tab-wrapper
          button.notifications__tab.notifications__tab--active @notifications-tab-active
           span.notifications__tab-badge @notifications-tab-badge
          div.notifications__tab-underline @notifications-tab-underline
       div.notifications__content-wrapper
        div.notifications__list
         button.notification-item @notification-item
          div.notification-item__picture @notification-item-picture
          div.notification-item__content
           span.notification-item__title-row
            span.notification-item__title @notification-item-title
           span.notification-item__description @notification-item-description
           span.notification-item__time @notification-item-time
          button.notification-item__dismiss @notification-item-dismiss
         button.notification-item.notification-item--unread @notification-item-unread
      div.profile__wrapper
       div
        section.profile-hero__content-box @profile-hero
         img.profile-hero__background-image @profile-hero-background-image
         div.profile-hero__background-overlay
          div.profile-hero__user-information
           button.profile-hero__avatar-button @profile-avatar-button
            div.profile-avatar
             img.profile-avatar__image @profile-avatar-image
           div.profile-hero__information
            div.profile-hero__display-name-container
             h2.profile-hero__display-name @profile-display-name
         div.profile-hero__hero-panel @profile-hero-panel
          div.profile-hero__actions @profile-hero-actions
        section.profile-hero__content-box
         div.profile-hero__background-overlay.profile-hero__background-overlay--transparent @profile-hero-overlay-transparent
         div.profile-hero__hero-panel.profile-hero__hero-panel--transparent @profile-hero-panel-transparent
          div.profile-hero__actions @profile-hero-plain-actions
        section.profile-content__section @profile-content
         div.profile-content__main
          div.profile-content__tabs
           div.profile-content__tab-wrapper
            button.profile-content__tab @profile-tab
           div.profile-content__tab-wrapper
            button.profile-content__tab.profile-content__tab--active @profile-tab-active
            div.profile-content__tab-underline @profile-tab-underline
          div.profile-content__tab-panels
           div.profile-content__tab-panel
            div
             div.profile-content__section-header @profile-section-header
             ul.profile-content__games-grid
              li
               li.user-library-game__wrapper @library-game
                button.vertical-cover-card
                 div.user-library-game__overlay @library-game-overlay
                  div.user-library-game__top-section
                   div.user-library-game__top-left
                    div.user-library-game__playtime @library-game-playtime
         div.profile-content__right-content
          div.profile-section @profile-section
           div.profile-section__header
            button.profile-section__button @profile-section-button
           div.profile-section__content
            div.profile-section__body
             div.user-stats__box @user-stats
              ul.user-stats__list
               li.user-stats__list-item @user-stats-item
                h3.user-stats__list-title @user-stats-title
                div.user-stats__stats-row @user-stats-row
                 p.user-stats__list-description @user-stats-description
               li.user-stats__list-item
                h3.user-stats__list-title
                button.user-stats__link @user-stats-link
                 small.user-stats__link--warning @user-stats-link-label
             div.badges-box__box
              div.badges-box__list
               div.badges-box__item @badges-item
                div.badges-box__item-content
                 h3.badges-box__item-title @badges-item-title
             div.recent-games__box @recent-games
              ul.recent-games__list
               li
                a.link.recent-games__list-item @recent-games-item
                 img.recent-games__game-image @recent-games-image
                 div.recent-games__game-details
                  span.recent-games__game-title @recent-games-title
                  div.recent-games__game-description @recent-games-description
             div.friends-box__box @friends-box
              ul.friends-box__list
               li
                a.link.friends-box__list-item @friends-box-item
                 div.friends-box__friend-details
                  span.friends-box__friend-name @friends-box-name
      section.downloads__container @downloads
       div.downloads__groups
        div.download-group.download-group--hero @download-hero
         div.download-group__hero-content
        div.download-group @download-group
         div.download-group__header
          div.download-group__header-title-group
           h2 @download-group-title
           h3.download-group__header-count @download-group-count
         ul.download-group__simple-list
          li.download-group__simple-card @download-card
           div.download-group__simple-info
            button.download-group__simple-title-button
             h3.download-group__simple-title @download-card-title
           div.download-group__simple-progress
            div.download-group__progress-bar.download-group__progress-bar--small @download-progress-bar
             div.download-group__progress-fill @download-progress-fill
      div.achievements-content__achievements-list
       section.achievements-content__achievements-list__section @achievements-section
        div.achievements-content__achievements-list__section__container @achievements-section-container
         div.achievements-content__achievements-list__section__container__banner
          img.achievements-content__achievements-list__section__container__banner-background @achievements-banner-image
          div.achievements-content__achievements-list__section__container__hero @achievements-hero
           div.achievements-content__achievements-list__section__container__hero__content
            a.link
             img.achievements-content__achievements-list__section__container__hero__content__game-logo @achievements-game-logo
            button.button.button--outline.achievements-content__compare-button @achievements-compare-button
          div.achievements-content__achievements-list__section__container__achievements-summary-wrapper @achievements-summary-wrapper
           div.achievements-content__user-summary @achievements-user-summary
            div.achievements-content__profile-avatar @achievements-profile-avatar
             img.achievements-content__profile-avatar-image
            div.achievements-content__user-summary__container @achievements-user-summary-container
             h1 @achievements-user-name
             div.achievements-content__user-summary__container__stats
              div.achievements-content__user-summary__container__stats__trophy-count @achievements-trophy-count
              span.achievements-content__user-summary__container__stats__percentage @achievements-percentage
             div.achievements-content__user-summary__container__stats__progress-track @achievements-progress-track
              div.achievements-content__user-summary__container__stats__progress-bar @achievements-progress-bar
        div.achievements__list-container
         ul.achievements__list.achievements__list--virtual
          li.achievements__item @achievement-item
           div.achievements__item-icon
            img.achievements__item-image.achievements__item-image--locked @achievement-item-image-locked
           div.achievements__item-content
            h4.achievements__item-title @achievement-item-title
             span.achievements__item-hidden-icon @achievement-item-hidden-icon
            p.achievements__item-description @achievement-item-description
           div.achievements__item-meta
            div.achievements__item-stats
             span.achievements__item-percentage @achievement-item-percentage
             div.achievements__item-points @achievement-item-points
          li.achievements__item.achievements__item--unlocked @achievement-item-unlocked
           div.achievements__item-icon
            img.achievements__item-image @achievement-item-image
           div.achievements__item-content
            h4.achievements__item-title @achievement-item-unlocked-title
  div.backdrop @backdrop
   div.modal @modal
    div.modal__header @modal-header
     div.modal__header-title
      h3 @modal-title
      p @modal-description
     button.modal__close-button @modal-close
      svg.modal__close-button-icon @modal-close-icon
    div.modal__content @modal-content
     button.button.button--primary @modal-button-primary
     button.button.button--outline @modal-button-outline
     button.button.button--danger @modal-button-danger
     div.shop-modal @shop-modal
      div.shop-modal__body
       div.shop-modal__profile @shop-modal-profile
       div.shop-modal__ticket @shop-modal-ticket
     div.repacks-modal__repacks @repacks
      button.button.button--dark.repacks-modal__repack-button @repack-button
       span.repacks-modal__availability-orb.repacks-modal__availability-orb--online
       p.repacks-modal__repack-title @repack-title
       p.repacks-modal__repack-info @repack-info
     div.game-options-modal__content
      aside.game-options-modal__sidebar @game-options-sidebar
       button.game-options-modal__sidebar-button @game-options-sidebar-button
        span.game-options-modal__sidebar-button-icon @game-options-sidebar-button-icon
       button.game-options-modal__sidebar-button.game-options-modal__sidebar-button--active @game-options-sidebar-button-active
     div.edit-profile-modal__body
      div.edit-profile-modal__preview-wrapper
       div.edit-profile-modal__preview @edit-profile-preview
        div.edit-profile-modal__preview-who
         span.framed-avatar
          div.profile-avatar
           img.profile-avatar__image
          img.framed-avatar__frame
         div.edit-profile-modal__preview-text
      div.edit-profile-modal__tabs
       div.profile-content__tabs
        div.profile-content__tab-wrapper
         button.profile-content__tab @edit-profile-tab
        div.profile-content__tab-wrapper
         button.profile-content__tab.profile-content__tab--active @edit-profile-tab-active
         div.profile-content__tab-underline @edit-profile-tab-underline
      div.edit-profile-modal__pane
       div.edit-profile-modal__name
       div.edit-profile-modal__section-header
       div.edit-profile-modal__grid
        button.edit-profile-modal__tile @edit-profile-tile
         span.edit-profile-modal__tile-art
          span.framed-avatar
           div.profile-avatar
            img.profile-avatar__image
           img.framed-avatar__frame
         span.edit-profile-modal__tile-label
          span.edit-profile-modal__tile-title
        button.edit-profile-modal__tile.edit-profile-modal__tile--selected @edit-profile-tile-selected
         span.edit-profile-modal__tile-art
          span.framed-avatar
           div.profile-avatar
            img.profile-avatar__image
           img.framed-avatar__frame
         span.edit-profile-modal__tile-label
      footer.edit-profile-modal__footer @edit-profile-footer
       span.edit-profile-modal__dirty
  div
   div.dropdown-menu__content @dropdown
    div.dropdown-menu__group
     div.dropdown-menu__title-bar @dropdown-title-bar
     div.dropdown-menu__item @dropdown-item
      div.dropdown-menu__item-icon @dropdown-item-icon
     div.dropdown-menu__item.dropdown-menu__item--danger @dropdown-item-danger
    div.dropdown-menu__separator @dropdown-separator
  div.context-menu @context-menu
   ul.context-menu__list
    li.context-menu__item-container
     div.context-menu__separator @context-menu-separator
     button.context-menu__item @context-menu-item
      span.context-menu__item-icon @context-menu-item-icon
      span.context-menu__item-label
     button.context-menu__item.context-menu__item--danger @context-menu-item-danger
  div.search-dropdown @search-dropdown
   div.search-dropdown__section
    div.search-dropdown__section-header
     span.search-dropdown__section-title @search-dropdown-title
    ul.search-dropdown__list
     li.search-dropdown__item-container
      button.search-dropdown__item @search-dropdown-item
       span.search-dropdown__item-text
      button.search-dropdown__item.search-dropdown__item--active @search-dropdown-item-active
  div.react-tooltip @tooltip
  span.react-loading-skeleton @skeleton
  header.window-title-bar @window-title-bar
   div.window-title-bar__controls
    button.window-title-bar__control @window-title-bar-control
    button.window-title-bar__control.window-title-bar__control--close @window-title-bar-close
  section
   div.achievement-notification.achievement-notification--top-left @achievement-notification
    div.achievement-notification__chip @achievement-notification-chip
     svg.achievement-notification__chip__icon @achievement-notification-chip-icon
     span.achievement-notification__chip__label @achievement-notification-chip-label
    div.achievement-notification__outer-container @achievement-notification-outer
     div.achievement-notification__container @achievement-notification-container
      div.achievement-notification__content
       img.achievement-notification__icon @achievement-notification-icon
       div.achievement-notification__text-container
        p.achievement-notification__title @achievement-notification-title
         span.achievement-notification__hidden-icon @achievement-notification-hidden-icon
        p.achievement-notification__description @achievement-notification-description
      div.achievement-notification__additional-overlay
       div.achievement-notification__dark-overlay @achievement-notification-dark-overlay
       img.achievement-notification__ellipses-overlay @achievement-notification-ellipses-overlay
       div.achievement-notification__trophy-overlay @achievement-notification-trophy-overlay
   div.achievement-notification.achievement-notification--top-left.achievement-notification--rare @achievement-notification-rare
    div.achievement-notification__chip @achievement-notification-rare-chip
    div.achievement-notification__outer-container
     div.achievement-notification__container @achievement-notification-rare-container
   div.achievement-notification.achievement-notification--top-left.achievement-notification--platinum @achievement-notification-platinum
    div.achievement-notification__chip @achievement-notification-platinum-chip
    div.achievement-notification__outer-container
     div.achievement-notification__container @achievement-notification-platinum-container
"#;

/// One element of the skeleton.
#[derive(Clone, Debug)]
pub struct Node {
    pub tag: String,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: Vec<String>,
    /// Classes added while the element is focused.
    pub focus_classes: Vec<String>,
    pub slot: Option<String>,
    pub parent: Option<usize>,
}

/// The skeleton's elements in document order (a parent before its children).
pub fn nodes() -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut stack: Vec<(usize, usize)> = Vec::new(); // (indent, node index)
    for line in outline().lines() {
        if line.trim().is_empty() {
            continue;
        }
        let indent = line.len() - line.trim_start().len();
        while stack.last().is_some_and(|(i, _)| *i >= indent) {
            stack.pop();
        }
        let mut node = Node {
            tag: String::new(),
            id: None,
            classes: Vec::new(),
            attrs: Vec::new(),
            focus_classes: Vec::new(),
            slot: None,
            parent: stack.last().map(|(_, n)| *n),
        };
        for (i, word) in line.split_whitespace().enumerate() {
            if let Some(slot) = word.strip_prefix('@') {
                node.slot = Some(slot.to_string());
            } else if let Some(class) = word.strip_prefix("+focus:") {
                node.focus_classes.push(class.to_string());
            } else if let Some(attr) = word.strip_prefix('[').and_then(|w| w.strip_suffix(']')) {
                node.attrs.push(attr.to_string());
            } else if i == 0 {
                let mut parts = word.split('.');
                let head = parts.next().unwrap_or_default();
                let (tag, id) = match head.split_once('#') {
                    Some((tag, id)) => (tag, Some(id.to_string())),
                    None => (head, None),
                };
                node.tag = tag.to_string();
                node.id = id;
                node.classes = parts
                    .filter(|c| !c.is_empty())
                    .map(str::to_string)
                    .collect();
            }
        }
        nodes.push(node);
        stack.push((indent, nodes.len() - 1));
    }
    add_icons(&mut nodes);
    nodes
}

/// The suffix of an icon slot: `<slot>::icon`.
pub const ICON_SUFFIX: &str = "::icon";

/// The Electron app draws glyphs as
/// `<svg class="octicon …" fill="currentColor">` inside the element. Each
/// slotted element without modeled children gets one (`<slot>::icon`), so
/// `button svg { fill }` and `.octicon { color }` rules reach the glyphs Hydra
/// draws there. Leaves only: a modeled element's own children keep their
/// `:last-child`.
fn add_icons(nodes: &mut Vec<Node>) {
    let mut has_child = vec![false; nodes.len()];
    for n in nodes.iter() {
        if let Some(p) = n.parent {
            has_child[p] = true;
        }
    }
    let leaves: Vec<(usize, String)> = nodes
        .iter()
        .enumerate()
        .filter(|(i, n)| {
            !has_child[*i]
                && !matches!(
                    n.tag.as_str(),
                    "svg" | "img" | "video" | "input" | "progress"
                )
        })
        .filter_map(|(i, n)| n.slot.clone().map(|s| (i, s)))
        .collect();
    for (parent, slot) in leaves {
        nodes.push(Node {
            tag: "svg".into(),
            id: None,
            classes: vec!["octicon".into()],
            attrs: Vec::new(),
            focus_classes: Vec::new(),
            slot: Some(format!("{slot}{ICON_SUFFIX}")),
            parent: Some(parent),
        });
    }
}

/// Slot names the UI asks for.
pub mod slots {
    pub const HTML: &str = "html";
    pub const BODY: &str = "body";
    pub const ROOT: &str = "root";
    pub const MAIN: &str = "main";
    pub const CONTAINER: &str = "container";
    pub const CONTENT: &str = "content";

    pub const TITLE_BAR: &str = "title-bar";
    pub const TITLE_BAR_TITLE: &str = "title-bar-title";
    pub const TITLE_BAR_VERSION: &str = "title-bar-version";
    pub const TITLE_BAR_ARROW: &str = "title-bar-arrow";
    pub const TITLE_BAR_SEARCH: &str = "title-bar-search";
    pub const TITLE_BAR_SEARCH_INPUT: &str = "title-bar-search-input";
    pub const TITLE_BAR_BIG_PICTURE: &str = "title-bar-big-picture";

    pub const TOAST: &str = "toast";
    pub const TOAST_TITLE: &str = "toast-title";
    pub const TOAST_MESSAGE: &str = "toast-message";
    pub const TOAST_PROGRESS: &str = "toast-progress";

    pub const SIDEBAR: &str = "sidebar";
    pub const SIDEBAR_CONTAINER: &str = "sidebar-container";
    pub const SIDEBAR_CONTENT: &str = "sidebar-content";
    pub const SIDEBAR_PROFILE: &str = "sidebar-profile";
    pub const SIDEBAR_PROFILE_BUTTON: &str = "sidebar-profile-button";
    pub const SIDEBAR_PROFILE_INFO: &str = "sidebar-profile-info";
    pub const SIDEBAR_SEARCH_ROW: &str = "sidebar-search-row";
    pub const SIDEBAR_PROFILE_TITLE: &str = "sidebar-profile-title";
    pub const SIDEBAR_PROFILE_SUBTITLE: &str = "sidebar-profile-subtitle";
    pub const SIDEBAR_AVATAR: &str = "sidebar-avatar";
    pub const SIDEBAR_MENU_ITEM: &str = "sidebar-menu-item";
    pub const SIDEBAR_MENU_ITEM_BUTTON: &str = "sidebar-menu-item-button";
    pub const SIDEBAR_MENU_ITEM_LABEL: &str = "sidebar-menu-item-label";
    pub const SIDEBAR_MENU_ITEM_ACTIVE: &str = "sidebar-menu-item-active";
    pub const SIDEBAR_MENU_ITEM_ACTIVE_BUTTON: &str = "sidebar-menu-item-active-button";
    pub const SIDEBAR_MENU_ITEM_ACTIVE_LABEL: &str = "sidebar-menu-item-active-label";
    pub const SIDEBAR_SEARCH: &str = "sidebar-search";
    pub const SIDEBAR_SEARCH_INPUT: &str = "sidebar-search-input";
    pub const SIDEBAR_SEARCH_FIELD: &str = "sidebar-search-field";
    pub const SIDEBAR_PLAY_BUTTON: &str = "sidebar-play-button";
    pub const SIDEBAR_ADD_BUTTON: &str = "sidebar-add-button";
    pub const SIDEBAR_GAME_LIST: &str = "sidebar-game-list";
    pub const SIDEBAR_GAME: &str = "sidebar-game";
    pub const SIDEBAR_GAME_BUTTON: &str = "sidebar-game-button";
    pub const SIDEBAR_GAME_ICON: &str = "sidebar-game-icon";
    pub const SIDEBAR_GAME_LABEL: &str = "sidebar-game-label";
    pub const SIDEBAR_GAME_ACTIVE: &str = "sidebar-game-active";
    pub const SIDEBAR_GAME_ACTIVE_BUTTON: &str = "sidebar-game-active-button";
    pub const SIDEBAR_GAME_ACTIVE_LABEL: &str = "sidebar-game-active-label";
    pub const SIDEBAR_HANDLE: &str = "sidebar-handle";

    pub const CONTENT_H2: &str = "content-h2";
    pub const CONTENT_H3: &str = "content-h3";
    pub const CONTENT_P: &str = "content-p";
    pub const CONTENT_SMALL: &str = "content-small";
    pub const CONTENT_LINK: &str = "content-link";

    pub const BUTTON_PRIMARY: &str = "button-primary";
    pub const BUTTON_OUTLINE: &str = "button-outline";
    pub const BUTTON_DARK: &str = "button-dark";
    pub const BUTTON_DANGER: &str = "button-danger";

    pub const TEXT_FIELD_LABEL: &str = "text-field-label";
    pub const TEXT_FIELD_PRIMARY: &str = "text-field-primary";
    pub const TEXT_FIELD_PRIMARY_INPUT: &str = "text-field-primary-input";
    pub const TEXT_FIELD_DARK: &str = "text-field-dark";
    pub const TEXT_FIELD_DARK_INPUT: &str = "text-field-dark-input";
    pub const TEXT_FIELD_PRIMARY_INPUT_READ_ONLY: &str = "text-field-primary-input-read-only";
    pub const TEXT_FIELD_DARK_INPUT_READ_ONLY: &str = "text-field-dark-input-read-only";
    pub const CHECKBOX: &str = "checkbox";
    pub const CHECKBOX_LABEL: &str = "checkbox-label";
    pub const CHECKBOX_CHECKED: &str = "checkbox-checked";
    pub const CHECKBOX_CHECKED_ICON: &str = "checkbox-checked-icon";
    pub const SELECT_FIELD: &str = "select-field";
    pub const SELECT_FIELD_OPTION: &str = "select-field-option";
    pub const BADGE: &str = "badge";

    pub const HOME: &str = "home";
    pub const HERO: &str = "hero";
    pub const HOME_CATEGORY: &str = "home-category";
    pub const HOME_CATEGORY_ACTIVE: &str = "home-category-active";
    pub const HOME_TITLE: &str = "home-title";
    pub const HERO_MEDIA: &str = "hero-media";
    pub const HOME_HEADER: &str = "home-header";
    pub const HOME_SURPRISE: &str = "home-surprise";
    pub const HOME_BUTTONS_LIST: &str = "home-buttons-list";
    pub const HOME_CARDS: &str = "home-cards";
    pub const GAME_CARD: &str = "game-card";
    pub const GAME_CARD_BACKDROP: &str = "game-card-backdrop";
    pub const GAME_CARD_CONTENT: &str = "game-card-content";
    pub const GAME_CARD_TITLE: &str = "game-card-title";
    pub const GAME_CARD_BADGE: &str = "game-card-badge";
    pub const GAME_CARD_TITLE_CONTAINER: &str = "game-card-title-container";
    pub const GAME_CARD_SOURCES: &str = "game-card-sources";
    pub const GAME_CARD_SPECIFICS: &str = "game-card-specifics";
    pub const GAME_CARD_SPECIFICS_ITEM: &str = "game-card-specifics-item";

    pub const LIBRARY: &str = "library";
    pub const LIBRARY_HEADER: &str = "library-header";
    pub const LIBRARY_TOOLBAR: &str = "library-toolbar";
    pub const LIBRARY_ACTION: &str = "library-action";
    pub const LIBRARY_GAMES: &str = "library-games";
    pub const LIBRARY_CARD: &str = "library-card";
    pub const LIBRARY_CARD_OVERLAY: &str = "library-card-overlay";
    pub const LIBRARY_CARD_PLAYTIME: &str = "library-card-playtime";
    pub const LIBRARY_CARD_IMAGE: &str = "library-card-image";
    pub const LIBRARY_CARD_LARGE: &str = "library-card-large";
    pub const LIBRARY_CARD_LARGE_OVERLAY: &str = "library-card-large-overlay";
    pub const LIBRARY_CARD_LARGE_INFO: &str = "library-card-large-info";

    pub const CATALOGUE: &str = "catalogue";
    pub const CATALOGUE_RESULT_COUNT: &str = "catalogue-result-count";
    pub const CATALOGUE_CONTENT: &str = "catalogue-content";
    pub const CATALOGUE_GAMES: &str = "catalogue-games";
    pub const GAME_ITEM: &str = "game-item";
    pub const GAME_ITEM_COVER_WRAPPER: &str = "game-item-cover-wrapper";
    pub const GAME_ITEM_DETAILS: &str = "game-item-details";
    pub const GAME_ITEM_COVER: &str = "game-item-cover";
    pub const GAME_ITEM_TITLE: &str = "game-item-title";
    pub const GAME_ITEM_GENRES: &str = "game-item-genres";
    pub const GAME_ITEM_BADGE: &str = "game-item-badge";
    pub const GAME_ITEM_PLUS: &str = "game-item-plus";
    pub const PAGINATION_BUTTON: &str = "pagination-button";
    pub const PAGINATION_BUTTON_ACTIVE: &str = "pagination-button-active";
    pub const CATALOGUE_FILTERS: &str = "catalogue-filters";
    pub const FILTER_SECTION: &str = "filter-section";
    pub const FILTER_SECTION_BUTTON: &str = "filter-section-button";
    pub const FILTER_SECTION_HEADER_COUNT: &str = "filter-section-header-count";
    pub const FILTER_SECTION_CONTENT: &str = "filter-section-content";
    pub const FILTER_SECTION_CONTENT_INNER: &str = "filter-section-content-inner";
    pub const RELEASE_YEAR_LABELS: &str = "release-year-labels";
    pub const RELEASE_YEAR_TRACK: &str = "release-year-track";
    pub const RELEASE_YEAR_RANGE: &str = "release-year-range";
    pub const FILTER_CHECKBOX: &str = "filter-checkbox";
    pub const FILTER_CHECKBOX_CHECKED: &str = "filter-checkbox-checked";
    pub const FILTER_SECTION_TITLE: &str = "filter-section-title";
    pub const FILTER_SECTION_ITEM: &str = "filter-section-item";
    pub const CATALOGUE_FILTERS_HINT: &str = "catalogue-filters-hint";
    pub const CATALOGUE_SORT_LABEL: &str = "catalogue-sort-label";
    pub const CATALOGUE_FILTERS_LIST: &str = "catalogue-filters-list";
    pub const FILTER_ITEM: &str = "filter-item";
    pub const FILTER_ITEM_ORB: &str = "filter-item-orb";
    pub const FILTER_ITEM_LABEL: &str = "filter-item-label";
    pub const FILTER_ITEM_REMOVE: &str = "filter-item-remove";
    pub const CATALOGUE_MODE_TOGGLE: &str = "catalogue-mode-toggle";
    pub const CATALOGUE_MODE_OPTION: &str = "catalogue-mode-option";
    pub const CATALOGUE_MODE_OPTION_ACTIVE: &str = "catalogue-mode-option-active";
    pub const FILTER_SECTION_ORB: &str = "filter-section-orb";
    pub const FILTER_SECTION_COUNT: &str = "filter-section-count";
    pub const FILTER_SECTION_SEARCH: &str = "filter-section-search";

    pub const GAME_DETAILS: &str = "game-details";
    pub const GAME_DETAILS_HERO: &str = "game-details-hero";
    pub const GAME_DETAILS_CLOUD_SYNC: &str = "game-details-cloud-sync";
    pub const HERO_PANEL: &str = "hero-panel";
    pub const HERO_PANEL_CONTENT: &str = "hero-panel-content";
    pub const HERO_PANEL_TEXT: &str = "hero-panel-text";
    pub const HERO_PANEL_ACTION_FIRST: &str = "hero-panel-action-first";
    pub const HERO_PANEL_ACTION: &str = "hero-panel-action";
    pub const HERO_PANEL_PROGRESS: &str = "hero-panel-progress";
    pub const GAME_DETAILS_DESCRIPTION_CONTAINER: &str = "game-details-description-container";
    pub const GAME_DETAILS_DESCRIPTION_CONTENT: &str = "game-details-description-content";
    pub const DESCRIPTION_HEADER: &str = "description-header";
    pub const DESCRIPTION_HEADER_INFO: &str = "description-header-info";
    pub const DESCRIPTION_HEADER_TEXT: &str = "description-header-text";
    pub const GALLERY_SLIDER: &str = "gallery-slider";
    pub const GALLERY_PREVIEW_BUTTON: &str = "gallery-preview-button";
    pub const GALLERY_PREVIEW_BUTTON_ACTIVE: &str = "gallery-preview-button-active";
    pub const GAME_DETAILS_DESCRIPTION_TITLE: &str = "game-details-description-title";
    pub const GAME_DETAILS_DESCRIPTION: &str = "game-details-description";
    pub const CONTENT_SIDEBAR: &str = "content-sidebar";
    pub const SIDEBAR_SECTION: &str = "sidebar-section";
    pub const SIDEBAR_SECTION_HEADER: &str = "sidebar-section-header";
    pub const SIDEBAR_SECTION_BUTTON: &str = "sidebar-section-button";
    pub const SIDEBAR_SECTION_TITLE: &str = "sidebar-section-title";
    pub const SIDEBAR_SECTION_CONTENT: &str = "sidebar-section-content";
    pub const ACHIEVEMENT_LIST_ITEM: &str = "achievement-list-item";
    pub const ACHIEVEMENTS_SECTION: &str = "achievements-section";
    pub const ACHIEVEMENTS_SECTION_CONTAINER: &str = "achievements-section-container";
    pub const ACHIEVEMENTS_BANNER_IMAGE: &str = "achievements-banner-image";
    pub const ACHIEVEMENTS_HERO: &str = "achievements-hero";
    pub const ACHIEVEMENTS_GAME_LOGO: &str = "achievements-game-logo";
    pub const ACHIEVEMENTS_COMPARE_BUTTON: &str = "achievements-compare-button";
    pub const ACHIEVEMENTS_SUMMARY_WRAPPER: &str = "achievements-summary-wrapper";
    pub const ACHIEVEMENTS_USER_SUMMARY: &str = "achievements-user-summary";
    pub const ACHIEVEMENTS_PROFILE_AVATAR: &str = "achievements-profile-avatar";
    pub const ACHIEVEMENTS_USER_SUMMARY_CONTAINER: &str = "achievements-user-summary-container";
    pub const ACHIEVEMENTS_USER_NAME: &str = "achievements-user-name";
    pub const ACHIEVEMENTS_TROPHY_COUNT: &str = "achievements-trophy-count";
    pub const ACHIEVEMENTS_PERCENTAGE: &str = "achievements-percentage";
    pub const ACHIEVEMENTS_PROGRESS_TRACK: &str = "achievements-progress-track";
    pub const ACHIEVEMENTS_PROGRESS_BAR: &str = "achievements-progress-bar";
    pub const ACHIEVEMENT_ITEM_IMAGE: &str = "achievement-item-image";
    pub const ACHIEVEMENT_ITEM_IMAGE_LOCKED: &str = "achievement-item-image-locked";
    pub const ACHIEVEMENT_ITEM_HIDDEN_ICON: &str = "achievement-item-hidden-icon";
    pub const ACHIEVEMENT_ITEM_PERCENTAGE: &str = "achievement-item-percentage";
    pub const ACHIEVEMENT_ITEM_POINTS: &str = "achievement-item-points";
    pub const REVIEWS_SECTION: &str = "reviews-section";
    pub const REVIEWS_TITLE: &str = "reviews-title";
    pub const REVIEWS_BADGE: &str = "reviews-badge";
    pub const REVIEW_SORT_OPTION: &str = "review-sort-option";
    pub const REVIEW_SORT_OPTION_ACTIVE: &str = "review-sort-option-active";
    pub const REVIEW_ITEM: &str = "review-item";
    pub const REVIEW_DISPLAY_NAME: &str = "review-display-name";
    pub const REVIEW_SCORE_STARS: &str = "review-score-stars";
    pub const REVIEW_PLAYTIME: &str = "review-playtime";
    pub const REVIEW_DATE: &str = "review-date";
    pub const REVIEW_CONTENT: &str = "review-content";
    pub const REVIEW_ACTIONS: &str = "review-actions";
    pub const VOTE_BUTTON: &str = "vote-button";
    pub const VOTE_BUTTON_ACTIVE: &str = "vote-button-active";
    pub const EDIT_CUSTOM_GAME_BUTTON: &str = "edit-custom-game-button";
    pub const HERO_PANEL_ACTIONS_SEPARATOR: &str = "hero-panel-actions-separator";
    pub const DESCRIPTION_TOGGLE: &str = "description-toggle";
    pub const HLTB_CATEGORY_LABEL_BOLD: &str = "hltb-category-label-bold";
    pub const RANDOMIZER_BUTTON: &str = "randomizer-button";
    pub const ACHIEVEMENT_LIST_IMAGE: &str = "achievement-list-image";
    pub const ACHIEVEMENT_LIST_IMAGE_LOCKED: &str = "achievement-list-image-locked";
    pub const ACHIEVEMENT_LIST_NAME: &str = "achievement-list-name";
    pub const ACHIEVEMENT_LIST_TIME: &str = "achievement-list-time";
    pub const SUBSCRIPTION_REQUIRED_BUTTON: &str = "subscription-required-button";
    pub const STATS_SECTION: &str = "stats-section";
    pub const STATS_CATEGORY: &str = "stats-category";
    pub const STATS_CATEGORY_TITLE: &str = "stats-category-title";
    pub const STATS_CATEGORY_VALUE: &str = "stats-category-value";
    pub const GALLERY_VIEWPORT: &str = "gallery-viewport";
    pub const GALLERY_MEDIA: &str = "gallery-media";
    pub const GALLERY_BUTTON_LEFT: &str = "gallery-button-left";
    pub const GALLERY_BUTTON_RIGHT: &str = "gallery-button-right";
    pub const GALLERY_PREVIEW_IMAGE: &str = "gallery-preview-image";
    pub const GALLERY_PREVIEW_IMAGE_ACTIVE: &str = "gallery-preview-image-active";
    pub const HLTB_CATEGORY: &str = "hltb-category";
    pub const HLTB_CATEGORY_LABEL: &str = "hltb-category-label";
    pub const REQUIREMENT_BUTTON: &str = "requirement-button";
    pub const REQUIREMENT_BUTTON_ACTIVE: &str = "requirement-button-active";
    pub const REQUIREMENT_DETAILS: &str = "requirement-details";

    pub const SETTINGS: &str = "settings";
    pub const SETTINGS_CONTENT: &str = "settings-content";
    pub const SETTINGS_SIDEBAR: &str = "settings-sidebar";
    pub const SETTINGS_SIDEBAR_BUTTON: &str = "settings-sidebar-button";
    pub const SETTINGS_SIDEBAR_BUTTON_LABEL: &str = "settings-sidebar-button-label";
    pub const SETTINGS_SIDEBAR_BUTTON_ACTIVE: &str = "settings-sidebar-button-active";
    pub const SETTINGS_SIDEBAR_BUTTON_ACTIVE_LABEL: &str = "settings-sidebar-button-active-label";
    pub const SETTINGS_PANEL: &str = "settings-panel";
    pub const SETTINGS_TITLE: &str = "settings-title";
    pub const SETTINGS_GROUP: &str = "settings-group";
    pub const SETTINGS_GROUP_TITLE: &str = "settings-group-title";
    pub const SETTINGS_GROUP_ROW_FIRST: &str = "settings-group-row-first";
    pub const SETTINGS_GROUP_FIELD: &str = "settings-group-field";
    pub const SETTINGS_GROUP_CHECKBOX: &str = "settings-group-checkbox";
    pub const SETTINGS_GROUP_ROW: &str = "settings-group-row";
    pub const THEME_LIST: &str = "theme-list";
    pub const THEME_CARD: &str = "theme-card";
    pub const THEME_CARD_TITLE: &str = "theme-card-title";
    pub const THEME_CARD_AUTHOR: &str = "theme-card-author";
    pub const THEME_CARD_AUTHOR_NAME: &str = "theme-card-author-name";
    pub const THEME_CARD_ACTIVE: &str = "theme-card-active";
    pub const THEME_CARD_ACTIVE_TITLE: &str = "theme-card-active-title";
    pub const DOWNLOAD_SOURCE: &str = "download-source";
    pub const DOWNLOAD_SOURCE_TITLE: &str = "download-source-title";

    pub const SHOP: &str = "shop";
    pub const SHOP_BAR: &str = "shop-bar";
    pub const SHOP_TABS: &str = "shop-tabs";
    pub const SHOP_TAB: &str = "shop-tab";
    pub const SHOP_TAB_LABEL: &str = "shop-tab-label";
    pub const SHOP_TAB_ACTIVE: &str = "shop-tab-active";
    pub const SHOP_SEARCH: &str = "shop-search";
    pub const SHOP_BALANCE: &str = "shop-balance";
    pub const SHOP_RAIL: &str = "shop-rail";
    pub const SHOP_CHIP: &str = "shop-chip";
    pub const SHOP_CHIP_ACTIVE: &str = "shop-chip-active";
    pub const SHOP_COLLECTION: &str = "shop-collection";
    pub const SHOP_COLLECTION_HEADER: &str = "shop-collection-header";
    pub const SHOP_COLLECTION_TITLE: &str = "shop-collection-title";
    pub const SHOP_COLLECTION_AUTHOR: &str = "shop-collection-author";
    pub const SHOP_CAROUSEL: &str = "shop-carousel";
    pub const SHOP_ITEM: &str = "shop-item";
    pub const SHOP_ITEM_ART: &str = "shop-item-art";
    pub const SHOP_TAG: &str = "shop-tag";
    pub const SHOP_ITEM_META: &str = "shop-item-meta";
    pub const SHOP_PRICE: &str = "shop-price";
    pub const SHOP_EMPTY: &str = "shop-empty";
    pub const SHOP_MODAL: &str = "shop-modal";
    pub const SHOP_MODAL_PROFILE: &str = "shop-modal-profile";
    pub const SHOP_MODAL_TICKET: &str = "shop-modal-ticket";

    pub const PROFILE_HERO: &str = "profile-hero";
    pub const PROFILE_DISPLAY_NAME: &str = "profile-display-name";
    pub const PROFILE_HERO_PANEL: &str = "profile-hero-panel";
    pub const PROFILE_CONTENT: &str = "profile-content";
    pub const PROFILE_TAB: &str = "profile-tab";
    pub const PROFILE_TAB_ACTIVE: &str = "profile-tab-active";
    pub const PROFILE_SECTION_HEADER: &str = "profile-section-header";
    pub const LIBRARY_GAME: &str = "library-game";
    pub const LIBRARY_GAME_OVERLAY: &str = "library-game-overlay";
    pub const PROFILE_SECTION: &str = "profile-section";
    pub const PROFILE_SECTION_BUTTON: &str = "profile-section-button";
    pub const USER_STATS: &str = "user-stats";
    pub const USER_STATS_ITEM: &str = "user-stats-item";
    pub const USER_STATS_TITLE: &str = "user-stats-title";
    pub const RECENT_GAMES: &str = "recent-games";
    pub const RECENT_GAMES_ITEM: &str = "recent-games-item";
    pub const RECENT_GAMES_TITLE: &str = "recent-games-title";
    pub const FRIENDS_BOX: &str = "friends-box";
    pub const FRIENDS_BOX_ITEM: &str = "friends-box-item";
    pub const FRIENDS_BOX_NAME: &str = "friends-box-name";
    pub const PROFILE_HERO_BACKGROUND_IMAGE: &str = "profile-hero-background-image";
    pub const PROFILE_AVATAR_BUTTON: &str = "profile-avatar-button";
    pub const PROFILE_AVATAR_IMAGE: &str = "profile-avatar-image";
    pub const PROFILE_HERO_ACTIONS: &str = "profile-hero-actions";
    /// The hero without a background image: the `--transparent` overlay and
    /// panel (a second `profile-hero__content-box`).
    pub const PROFILE_HERO_OVERLAY_TRANSPARENT: &str = "profile-hero-overlay-transparent";
    pub const PROFILE_HERO_PANEL_TRANSPARENT: &str = "profile-hero-panel-transparent";
    pub const PROFILE_HERO_PLAIN_ACTIONS: &str = "profile-hero-plain-actions";
    pub const PROFILE_TAB_UNDERLINE: &str = "profile-tab-underline";
    pub const LIBRARY_GAME_PLAYTIME: &str = "library-game-playtime";
    pub const USER_STATS_ROW: &str = "user-stats-row";
    pub const USER_STATS_DESCRIPTION: &str = "user-stats-description";
    pub const USER_STATS_LINK: &str = "user-stats-link";
    pub const USER_STATS_LINK_LABEL: &str = "user-stats-link-label";
    pub const BADGES_ITEM: &str = "badges-item";
    pub const BADGES_ITEM_TITLE: &str = "badges-item-title";
    pub const RECENT_GAMES_IMAGE: &str = "recent-games-image";
    pub const RECENT_GAMES_DESCRIPTION: &str = "recent-games-description";
    pub const REPACKS: &str = "repacks";
    pub const REPACK_BUTTON: &str = "repack-button";
    pub const REPACK_TITLE: &str = "repack-title";
    pub const REPACK_INFO: &str = "repack-info";
    pub const EDIT_PROFILE_PREVIEW: &str = "edit-profile-preview";
    pub const EDIT_PROFILE_TAB: &str = "edit-profile-tab";
    pub const EDIT_PROFILE_TAB_ACTIVE: &str = "edit-profile-tab-active";
    pub const EDIT_PROFILE_TAB_UNDERLINE: &str = "edit-profile-tab-underline";
    pub const EDIT_PROFILE_TILE: &str = "edit-profile-tile";
    pub const EDIT_PROFILE_TILE_SELECTED: &str = "edit-profile-tile-selected";
    pub const EDIT_PROFILE_FOOTER: &str = "edit-profile-footer";

    pub const DOWNLOADS: &str = "downloads";
    pub const DOWNLOAD_HERO: &str = "download-hero";
    pub const DOWNLOAD_GROUP: &str = "download-group";
    pub const DOWNLOAD_GROUP_TITLE: &str = "download-group-title";
    pub const DOWNLOAD_CARD: &str = "download-card";
    pub const DOWNLOAD_CARD_TITLE: &str = "download-card-title";
    pub const DOWNLOAD_PROGRESS_BAR: &str = "download-progress-bar";
    pub const DOWNLOAD_PROGRESS_FILL: &str = "download-progress-fill";

    pub const ACHIEVEMENT_ITEM: &str = "achievement-item";
    pub const ACHIEVEMENT_ITEM_TITLE: &str = "achievement-item-title";
    pub const ACHIEVEMENT_ITEM_DESCRIPTION: &str = "achievement-item-description";
    pub const ACHIEVEMENT_ITEM_UNLOCKED: &str = "achievement-item-unlocked";
    pub const ACHIEVEMENT_ITEM_UNLOCKED_TITLE: &str = "achievement-item-unlocked-title";

    pub const BACKDROP: &str = "backdrop";
    pub const MODAL: &str = "modal";
    pub const MODAL_HEADER: &str = "modal-header";
    pub const MODAL_TITLE: &str = "modal-title";
    pub const MODAL_DESCRIPTION: &str = "modal-description";
    pub const MODAL_CLOSE: &str = "modal-close";
    pub const MODAL_CLOSE_ICON: &str = "modal-close-icon";
    pub const SETTINGS_SIDEBAR_GROUP: &str = "settings-sidebar-group";
    pub const SETTINGS_SIDEBAR_DIVIDER: &str = "settings-sidebar-divider";
    pub const SETTINGS_SIDEBAR_GROUP_LABEL: &str = "settings-sidebar-group-label";
    pub const GAME_OPTIONS_SIDEBAR: &str = "game-options-sidebar";
    pub const GAME_OPTIONS_SIDEBAR_BUTTON: &str = "game-options-sidebar-button";
    pub const GAME_OPTIONS_SIDEBAR_BUTTON_ICON: &str = "game-options-sidebar-button-icon";
    pub const GAME_OPTIONS_SIDEBAR_BUTTON_ACTIVE: &str = "game-options-sidebar-button-active";
    pub const NOTIFICATIONS: &str = "notifications";
    pub const NOTIFICATIONS_TAB: &str = "notifications-tab";
    pub const NOTIFICATIONS_TAB_ACTIVE: &str = "notifications-tab-active";
    pub const NOTIFICATIONS_TAB_BADGE: &str = "notifications-tab-badge";
    pub const NOTIFICATIONS_TAB_UNDERLINE: &str = "notifications-tab-underline";
    pub const NOTIFICATION_ITEM: &str = "notification-item";
    pub const NOTIFICATION_ITEM_UNREAD: &str = "notification-item-unread";
    pub const NOTIFICATION_ITEM_PICTURE: &str = "notification-item-picture";
    pub const NOTIFICATION_ITEM_TITLE: &str = "notification-item-title";
    pub const NOTIFICATION_ITEM_DESCRIPTION: &str = "notification-item-description";
    pub const NOTIFICATION_ITEM_TIME: &str = "notification-item-time";
    pub const NOTIFICATION_ITEM_DISMISS: &str = "notification-item-dismiss";
    pub const TOAST_CLOSE: &str = "toast-close";
    pub const SIDEBAR_PLAY_BUTTON_ACTIVE: &str = "sidebar-play-button-active";
    pub const SIDEBAR_GAME_BADGE: &str = "sidebar-game-badge";
    pub const DOWNLOAD_SOURCE_NAVIGATE: &str = "download-source-navigate";
    pub const DOWNLOAD_SOURCE_NAVIGATE_LABEL: &str = "download-source-navigate-label";
    pub const DOWNLOAD_GROUP_COUNT: &str = "download-group-count";
    pub const HOME_TITLE_ICON: &str = "home-title-icon";
    pub const HOME_ICON_WRAPPER: &str = "home-icon-wrapper";
    pub const MODAL_CONTENT: &str = "modal-content";
    pub const MODAL_BUTTON_PRIMARY: &str = "modal-button-primary";
    pub const MODAL_BUTTON_OUTLINE: &str = "modal-button-outline";
    pub const MODAL_BUTTON_DANGER: &str = "modal-button-danger";

    pub const DROPDOWN: &str = "dropdown";
    pub const DROPDOWN_ITEM: &str = "dropdown-item";
    pub const DROPDOWN_SEPARATOR: &str = "dropdown-separator";
    pub const DROPDOWN_TITLE_BAR: &str = "dropdown-title-bar";
    pub const DROPDOWN_ITEM_ICON: &str = "dropdown-item-icon";
    pub const DROPDOWN_ITEM_DANGER: &str = "dropdown-item-danger";
    pub const CONTEXT_MENU: &str = "context-menu";
    pub const CONTEXT_MENU_SEPARATOR: &str = "context-menu-separator";
    pub const CONTEXT_MENU_ITEM: &str = "context-menu-item";
    pub const CONTEXT_MENU_ITEM_ICON: &str = "context-menu-item-icon";
    pub const CONTEXT_MENU_ITEM_DANGER: &str = "context-menu-item-danger";
    pub const PROFILE_MENU: &str = "profile-menu";
    pub const PROFILE_MENU_ITEM: &str = "profile-menu-item";
    pub const PROFILE_MENU_ITEM_DANGER: &str = "profile-menu-item-danger";
    pub const PROFILE_MENU_SEPARATOR: &str = "profile-menu-separator";
    pub const SEARCH_DROPDOWN: &str = "search-dropdown";
    pub const SEARCH_DROPDOWN_TITLE: &str = "search-dropdown-title";
    pub const SEARCH_DROPDOWN_ITEM: &str = "search-dropdown-item";
    pub const SEARCH_DROPDOWN_ITEM_ACTIVE: &str = "search-dropdown-item-active";
    pub const TOOLTIP: &str = "tooltip";
    pub const SKELETON: &str = "skeleton";
    pub const SIDEBAR_MENU_ITEM_ICON: &str = "sidebar-menu-item-icon";
    pub const SIDEBAR_MENU_ITEM_ACTIVE_ICON: &str = "sidebar-menu-item-active-icon";
    pub const WINDOW_TITLE_BAR: &str = "window-title-bar";
    pub const WINDOW_TITLE_BAR_CONTROL: &str = "window-title-bar-control";
    pub const WINDOW_TITLE_BAR_CLOSE: &str = "window-title-bar-close";

    pub const ACHIEVEMENT_NOTIFICATION: &str = "achievement-notification";
    pub const ACHIEVEMENT_NOTIFICATION_OUTER: &str = "achievement-notification-outer";
    pub const ACHIEVEMENT_NOTIFICATION_CONTAINER: &str = "achievement-notification-container";
    pub const ACHIEVEMENT_NOTIFICATION_ICON: &str = "achievement-notification-icon";
    pub const ACHIEVEMENT_NOTIFICATION_TITLE: &str = "achievement-notification-title";
    pub const ACHIEVEMENT_NOTIFICATION_DESCRIPTION: &str = "achievement-notification-description";
    pub const ACHIEVEMENT_NOTIFICATION_CHIP: &str = "achievement-notification-chip";
    pub const ACHIEVEMENT_NOTIFICATION_CHIP_ICON: &str = "achievement-notification-chip-icon";
    pub const ACHIEVEMENT_NOTIFICATION_CHIP_LABEL: &str = "achievement-notification-chip-label";
    pub const ACHIEVEMENT_NOTIFICATION_RARE_CHIP: &str = "achievement-notification-rare-chip";
    pub const ACHIEVEMENT_NOTIFICATION_PLATINUM_CHIP: &str =
        "achievement-notification-platinum-chip";
    pub const ACHIEVEMENT_NOTIFICATION_HIDDEN_ICON: &str = "achievement-notification-hidden-icon";
    pub const ACHIEVEMENT_NOTIFICATION_DARK_OVERLAY: &str = "achievement-notification-dark-overlay";
    pub const ACHIEVEMENT_NOTIFICATION_ELLIPSES_OVERLAY: &str =
        "achievement-notification-ellipses-overlay";
    pub const ACHIEVEMENT_NOTIFICATION_TROPHY_OVERLAY: &str =
        "achievement-notification-trophy-overlay";
    pub const ACHIEVEMENT_NOTIFICATION_RARE: &str = "achievement-notification-rare";
    pub const ACHIEVEMENT_NOTIFICATION_RARE_CONTAINER: &str =
        "achievement-notification-rare-container";
    pub const ACHIEVEMENT_NOTIFICATION_PLATINUM: &str = "achievement-notification-platinum";
    pub const ACHIEVEMENT_NOTIFICATION_PLATINUM_CONTAINER: &str =
        "achievement-notification-platinum-container";
}
