;;; roam_emacs_check.el --- org-roam's view of a notes folder, as TSV (Grimacs, issue #492)  -*- lexical-binding: t -*-

;; Run by tools/roam_emacs_check.sh in `emacs --batch -Q', never by hand on real notes:
;;   emacs --batch -Q -l tools/roam_emacs_check.el NOTES-DIR DB-DIR OUT-FILE
;; ELPA names the folder holding org-roam and its dependencies; MD_ROAM_DIR (optional) an md-roam checkout.
;; org-roam-directory is NOTES-DIR (a temporary copy) and org-roam-db-location is inside DB-DIR: nothing of the
;; user's own notes or database is read or written. org-id's locations file goes to the temporary HOME the
;; script gives Emacs.
;;
;; OUT-FILE gets one line per row, sorted by the script:
;;   node  <id> <title> <file relative to notes> <level>
;;   alias <id> <alias>
;;   tag   <id> <tag>
;;   ref   <id> <ref as written: @key for a citation, else type:path>
;;   link  <source id> <destination id>      (id links only)

(setq debug-on-error nil
      make-backup-files nil
      create-lockfiles nil
      auto-save-default nil
      auto-save-list-file-prefix nil
      org-id-track-globally nil)

(let ((elpa (getenv "ELPA")))
  (unless (and elpa (file-directory-p elpa))
    (error "ELPA is not a folder"))
  (dolist (d (directory-files elpa t "\\`\\(org-roam-2\\|emacsql-2\\|dash-2\\|magit-section-2\\|compat-\\|cond-let-\\|llama-\\|s-2\\|f-2\\)"))
    (when (file-directory-p d)
      (add-to-list 'load-path d))))

(require 'org-roam)

(let* ((args command-line-args-left)
       (notes (file-name-as-directory (expand-file-name (nth 0 args))))
       (db (expand-file-name "org-roam.db" (nth 1 args)))
       (out (expand-file-name (nth 2 args)))
       (md (getenv "MD_ROAM_DIR"))
       (rows nil))
  (setq command-line-args-left nil)
  (setq org-roam-directory notes
        org-roam-db-location db
        org-roam-verbose nil
        ;; Grimacs's own skips: a component starting with `.' or `#', a name holding `:'
        org-roam-file-exclude-regexp "\\(?:\\`\\|/\\)[.#]\\|:")
  (when (and md (file-directory-p md))
    (add-to-list 'load-path md)
    (require 'md-roam)
    (setq org-roam-file-extensions '("org" "md"))
    (md-roam-mode 1))
  (org-roam-db-sync)
  (let ((rel (lambda (f) (file-relative-name f notes)))
        (clean (lambda (s) (replace-regexp-in-string "[\t\n\r]" " " (format "%s" s)))))
    (dolist (r (org-roam-db-query [:select [id title file level] :from nodes]))
      (push (format "node\t%s\t%s\t%s\t%s" (nth 0 r) (funcall clean (nth 1 r)) (funcall rel (nth 2 r)) (nth 3 r)) rows))
    (dolist (r (org-roam-db-query [:select [node-id alias] :from aliases]))
      (push (format "alias\t%s\t%s" (nth 0 r) (funcall clean (nth 1 r))) rows))
    (dolist (r (org-roam-db-query [:select [node-id tag] :from tags]))
      (push (format "tag\t%s\t%s" (nth 0 r) (funcall clean (nth 1 r))) rows))
    (dolist (r (org-roam-db-query [:select [node-id ref type] :from refs]))
      (push (format "ref\t%s\t%s" (nth 0 r)
                    (if (equal (nth 2 r) "cite")
                        (concat "@" (nth 1 r))
                      (concat (nth 2 r) ":" (nth 1 r))))
            rows))
    (dolist (r (org-roam-db-query [:select [source dest] :from links :where (= type "id")]))
      (push (format "link\t%s\t%s" (nth 0 r) (nth 1 r)) rows)))
  (with-temp-file out
    (dolist (l (sort rows #'string<))
      (insert l "\n"))))

;;; roam_emacs_check.el ends here
