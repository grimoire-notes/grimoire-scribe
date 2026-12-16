;;; init.el with mistakes (grimacs_26_init_errors)
(setq which-key-idle-delay 0.5)
(keymap-global-set "C-c j" #'org-todoo)
(keymap-global-set "C-x" #'undo)
(use-package magit
  :bind ("C-c g" . magit-status))
(keymap-global-set "C-c y" #'undo)
(setq org-pretty-entities t
