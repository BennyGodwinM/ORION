%% orionguide.cls - the ORION User Guide book class (XeLaTeX / LuaLaTeX).
%% Brand: docs/design/brand.md. Light palette (the PDF defaults to light), IBM Plex Serif 500
%% titles, IBM Plex Sans body, IBM Plex Mono labels/code/data, hairline rules, mono blue label
%% tags above each heading, FIG/TBL captions. Fonts are loaded from ./fonts (bundled, SIL OFL).
\NeedsTeXFormat{LaTeX2e}
\ProvidesClass{orionguide}[2026/12/11 ORION User Guide]
\DeclareOption*{\PassOptionsToClass{\CurrentOption}{book}}
\ProcessOptions\relax
\LoadClass[11pt,twoside,openright]{book}

\RequirePackage{iftex}
\ifPDFTeX\ClassError{orionguide}{Use XeLaTeX or LuaLaTeX}{The guide needs system fonts (fontspec).}\fi
\RequirePackage{xcolor}
\RequirePackage{amsmath,amssymb}
\RequirePackage{unicode-math}

% ---- palette (brand.md, light) ---------------------------------------------------------
\definecolor{sfInk}{HTML}{0B0C0E}
\definecolor{sfMuted}{HTML}{5B6068}
\definecolor{sfBlue}{HTML}{1F5FD0}      % blue text and links
\definecolor{sfBlueFill}{HTML}{2F6FEB}  % blue fill
\definecolor{sfSurface}{HTML}{F6F7F9}
\definecolor{sfHair}{HTML}{E3E5E9}
\definecolor{sfAmber}{HTML}{A85F00}
\definecolor{sfAmberFill}{HTML}{E0900A}
\definecolor{sfWarn}{HTML}{8A4B00}
\definecolor{sfError}{HTML}{B01E1E}
\colorlet{sfBlueTint}{sfBlueFill!9!white}
\colorlet{sfAmberTint}{sfAmberFill!10!white}
\colorlet{sfWarnTint}{sfWarn!8!white}
\colorlet{sfErrorTint}{sfError!7!white}

% ---- fonts -----------------------------------------------------------------------------
\RequirePackage{fontspec}
\defaultfontfeatures{Ligatures=TeX}
\setmainfont{IBMPlexSans}[Scale=0.955,Path=./fonts/,Extension=.ttf,UprightFont=*-Regular,BoldFont=*-SemiBold,
  ItalicFont=*-Italic,BoldItalicFont=*-SemiBoldItalic]
\setsansfont{IBMPlexSans}[Scale=0.955,Path=./fonts/,Extension=.ttf,UprightFont=*-Regular,BoldFont=*-SemiBold,
  ItalicFont=*-Italic,BoldItalicFont=*-SemiBoldItalic]
\setmonofont{IBMPlexMono}[Path=./fonts/,Extension=.ttf,UprightFont=*-Regular,BoldFont=*-SemiBold,
  ItalicFont=*-Italic,BoldItalicFont=*-SemiBoldItalic,Scale=0.88,Ligatures={NoCommon,NoRequired,NoContextual}]
\newfontfamily\sfTitleFont{IBMPlexSerif}[Path=./fonts/,Extension=.ttf,UprightFont=*-Medium,
  ItalicFont=*-MediumItalic,BoldFont=*-SemiBold,BoldItalicFont=*-SemiBoldItalic]
\newfontfamily\sfMonoFont{IBMPlexMono}[Path=./fonts/,Extension=.ttf,UprightFont=*-Medium,BoldFont=*-SemiBold,
  ItalicFont=*-MediumItalic,Scale=0.88,LetterSpace=8]
\newcommand{\sfLabel}[1]{{\sfMonoFont\scriptsize\color{sfBlue}\MakeUppercase{#1}}}
\renewcommand{\familydefault}{\rmdefault}

% ---- maths: IBM Plex Sans letters and digits, Latin Modern Math only for operators/symbols ----
\setmathfont{latinmodern-math.otf}
\setmathfont[Path=./fonts/,range={\mathup/{num,Latin,latin,Greek,greek}}]{IBMPlexSans-Regular.ttf}
\setmathfont[Path=./fonts/,range={\mathit/{Latin,latin,Greek,greek}}]{IBMPlexSans-Italic.ttf}
\setmathfont[Path=./fonts/,range={\mathbfup/{Latin,latin,num},\mathbfit/{Latin,latin}}]{IBMPlexSans-SemiBold.ttf}

% ---- page geometry: narrow reading column, wide outer margin ---------------------------
\RequirePackage[a4paper,inner=27mm,outer=44mm,top=27mm,bottom=32mm,headheight=14pt,headsep=8mm,
  footskip=14mm]{geometry}
\RequirePackage{microtype}
\RequirePackage{setspace}
\setstretch{1.17}
\setlength{\parindent}{0pt}
\setlength{\parskip}{0.62em plus 0.15em minus 0.1em}
\setlength{\emergencystretch}{3em}
\raggedbottom
\RequirePackage{etoolbox}
\RequirePackage{enumitem}
\setlist{nosep,leftmargin=*,itemsep=2pt}
\setlist[itemize]{label={\color{sfBlue}\textbullet}}
\RequirePackage{graphicx}
\def\maxwidth{\ifdim\Gin@nat@width>\linewidth\linewidth\else\Gin@nat@width\fi}
\def\maxheight{\ifdim\Gin@nat@height>0.62\textheight 0.62\textheight\else\Gin@nat@height\fi}
\setkeys{Gin}{width=\maxwidth,height=\maxheight,keepaspectratio}
\def\fps@figure{htbp}
\RequirePackage{upquote}

% ---- pandoc compatibility ---------------------------------------------------------------
\providecommand{\tightlist}{\setlength{\itemsep}{0pt}\setlength{\parskip}{0pt}}
\RequirePackage{longtable,booktabs,array,calc,colortbl}
\patchcmd\longtable{\par}{\if@noskipsec\mbox{}\fi\par}{}{}
\IfFileExists{footnotehyper.sty}{\usepackage{footnotehyper}}{\usepackage{footnote}}
\makesavenoteenv{longtable}
\setlength{\heavyrulewidth}{0.5pt}\setlength{\lightrulewidth}{0.3pt}
\renewcommand{\arraystretch}{1.25}
\AtBeginEnvironment{longtable}{\small\arrayrulecolor{sfHair}}
\newlength{\cslhangindent}\setlength{\cslhangindent}{1.5em}
\newlength{\csllabelwidth}\setlength{\csllabelwidth}{3em}
\newlength{\cslentryspacingunit}\setlength{\cslentryspacingunit}{\parskip}
\newenvironment{CSLReferences}[2]{\setlength{\parindent}{0pt}\ifodd #1\let\oldpar\par\def\par{\hangindent=\cslhangindent\oldpar}\fi\setlength{\parskip}{#2\cslentryspacingunit}}{}
\newcommand{\CSLBlock}[1]{#1\hfill\break}
\newcommand{\CSLLeftMargin}[1]{\parbox[t]{\csllabelwidth}{#1}}
\newcommand{\CSLRightInline}[1]{\parbox[t]{\linewidth - \csllabelwidth}{#1}\break}
\newcommand{\CSLIndent}[1]{\hspace{\cslhangindent}#1}

% ---- captions: FIG 1.1 / TBL 1.1 in mono blue --------------------------------------------
\RequirePackage[format=plain,justification=raggedright,singlelinecheck=false,font={footnotesize,color=sfMuted},
  labelfont={color=sfBlue},labelsep=quad,skip=6pt]{caption}
\DeclareCaptionLabelFormat{brand}{{\sfMonoFont\MakeUppercase{#1}~#2}}
\captionsetup{labelformat=brand}
\renewcommand{\figurename}{Fig}
\renewcommand{\tablename}{Tbl}
\captionsetup[table]{position=above}
\captionsetup[figure]{position=below}

% ---- headings: mono blue label tag above a serif title ------------------------------------
\RequirePackage{titlesec}
\RequirePackage{tikz}
\newcommand{\sfHair}[1][0.4pt]{\par\vspace{2pt}{\color{sfHair}\hrule height #1}\par}
\titleformat{\part}[display]{\thispagestyle{empty}}{\sfLabel{Part~\thepart}}{14pt}{\sfTitleFont\fontsize{34}{38}\selectfont}
\titleformat{name=\chapter}[display]{}{\sfLabel{\sfChapName~\thechapter}}{14pt}
  {\sfTitleFont\fontsize{27}{31}\selectfont\raggedright}[\vspace{4pt}\sfHair]
\titleformat{name=\chapter,numberless}[display]{}{}{0pt}
  {\sfTitleFont\fontsize{27}{31}\selectfont\raggedright}[\vspace{4pt}\sfHair]
\titlespacing*{\chapter}{0pt}{26pt}{26pt}
\titleformat{\section}[display]{\raggedright}{\sfLabel{Section~\thesection}}{4pt}{\sfTitleFont\fontsize{16}{19}\selectfont}
\titlespacing*{\section}{0pt}{22pt plus 4pt minus 2pt}{8pt plus 2pt}
\titleformat{\subsection}[hang]{\raggedright\bfseries\fontsize{11.5}{14}\selectfont}{{\sfMonoFont\footnotesize\color{sfBlue}\thesubsection}}{10pt}{}
\titlespacing*{\subsection}{0pt}{16pt plus 3pt minus 2pt}{5pt plus 1pt}
\titleformat{\subsubsection}[hang]{\raggedright\bfseries\fontsize{10.5}{13}\selectfont}{{\sfMonoFont\scriptsize\color{sfBlue}\thesubsubsection}}{10pt}{}
\titlespacing*{\subsubsection}{0pt}{12pt plus 2pt minus 1pt}{3pt}
\titleformat{\paragraph}[runin]{\bfseries}{}{0pt}{}
\setcounter{secnumdepth}{3}
\setcounter{tocdepth}{1}
\newcommand{\sfChapName}{Chapter}
\let\sfOrigAppendix\appendix
\renewcommand{\appendix}{\sfOrigAppendix\renewcommand{\sfChapName}{Appendix}}
\renewcommand{\thesection}{\thechapter.\arabic{section}}

% ---- status tag (DRAFT / REV A / VERIFIED) ----------------------------------------------
\RequirePackage[most]{tcolorbox}
\newcommand{\statustag}[1]{\par\vspace{-10pt}\noindent\tcbox[on line,boxrule=0.5pt,colback=white,colframe=sfBlue,
  arc=2.2mm,left=1.5mm,right=1.5mm,top=0.4mm,bottom=0.4mm,boxsep=0pt]{\sfMonoFont\scriptsize\color{sfBlue}\MakeUppercase{#1}}\par\vspace{6pt}}
\newcommand{\guikbd}[1]{\tcbox[on line,boxrule=0.4pt,colback=sfSurface,colframe=sfMuted!60,arc=0.8mm,left=1pt,right=1pt,
  top=0pt,bottom=0pt,boxsep=0.6pt,nobeforeafter]{\sfMonoFont\footnotesize\color{sfInk}#1}}

% ---- callouts -------------------------------------------------------------------------------
\colorlet{sfC@note}{sfBlue}\colorlet{sfB@note}{sfBlueTint}
\colorlet{sfC@tip}{sfBlue}\colorlet{sfB@tip}{sfBlueTint}
\colorlet{sfC@important}{sfAmber}\colorlet{sfB@important}{sfAmberTint}
\colorlet{sfC@warning}{sfWarn}\colorlet{sfB@warning}{sfWarnTint}
\colorlet{sfC@danger}{sfError}\colorlet{sfB@danger}{sfErrorTint}
\colorlet{sfC@example}{sfMuted}\colorlet{sfB@example}{sfSurface}
\colorlet{sfC@seealso}{sfMuted}\colorlet{sfB@seealso}{sfSurface}
\newtcolorbox{callout}[2]{enhanced,breakable,colback=sfB@#1,colframe=sfHair,boxrule=0.4pt,arc=2mm,
  borderline west={2pt}{0pt}{sfC@#1},left=4mm,right=3mm,top=2.5mm,bottom=2.5mm,before skip=10pt,after skip=10pt,
  fontupper=\small,overlay unbroken and first={}, before upper={\parindent0pt\par{\sfMonoFont\scriptsize\color{sfC@#1}\MakeUppercase{#2}}\par\vspace{2pt}},
  breakable}

% ---- code (pandoc's Shaded environment is mapped to a hairline panel) ------------------------
\RequirePackage{fancyvrb}
\RequirePackage{fvextra}
\fvset{breaklines=true,breakanywhere=true,breaksymbolleft={},breakindent=1.2em}
% IBM Plex has no straight phi (U+03D5, what unicode-math means by \phi): use the curly one
\AtBeginDocument{\let\phi\varphi}
% the same for the lunate epsilon (U+03F5, unicode-math's \epsilon)
\AtBeginDocument{\let\epsilon\varepsilon}
\RequirePackage{newunicodechar}
\newunicodechar{ϕ}{φ}
\newunicodechar{ϵ}{ε}
% the app's field-help glyph (U+24D8) is not in Plex: draw a circled i
\newunicodechar{ⓘ}{\textcircled{\scriptsize i}}
\newcommand{\sfinline}[1]{\texttt{#1}}
% a figure's `source=` line: printed under the caption, left out of the list of figures
\newcommand{\figsource}[1]{\ifx\protect\@typeset@protect\\[2pt]{\sfMonoFont\footnotesize\color{sfMuted}#1}\fi}
\newenvironment{sfCode}{\par\vspace{4pt}\begin{tcolorbox}[enhanced,breakable,colback=sfSurface,colframe=sfHair,boxrule=0.4pt,
  arc=2mm,left=2.5mm,right=2mm,top=2mm,bottom=2mm,before skip=6pt,after skip=8pt]\setlength{\parskip}{0pt}}{\end{tcolorbox}\par}

% ---- headers and footers --------------------------------------------------------------------
\RequirePackage{fancyhdr}
\newcommand{\sfHeaderLabel}[1]{{\sfMonoFont\fontsize{6.6}{8}\selectfont\color{sfMuted}\MakeUppercase{#1}}}
\fancypagestyle{plain}{\fancyhf{}\renewcommand{\headrulewidth}{0pt}%
  \fancyfoot[LE,RO]{\sfFooterRight}\fancyfoot[LO,RE]{\sfFooterLeft}\renewcommand{\footrulewidth}{0pt}}
\pagestyle{fancy}
\fancyhf{}
\renewcommand{\headrulewidth}{0.3pt}\renewcommand{\headrule}{{\color{sfHair}\hrule width\headwidth height\headrulewidth}}
\renewcommand{\footrulewidth}{0.3pt}\renewcommand{\footrule}{{\color{sfHair}\vskip-\footruleskip\vskip-\footrulewidth\hrule width\headwidth height\footrulewidth\vskip\footruleskip}}
\fancyhead[LE]{\sfHeaderLabel{ORION User Guide}}
\fancyhead[RE]{\sfHeaderLabel{\leftmark}}
\fancyhead[LO]{\sfHeaderLabel{\rightmark}}
\fancyhead[RO]{\sfHeaderLabel{v\guideversion}}
\fancyfoot[LE,RO]{\sfFooterRight}
\fancyfoot[LO,RE]{\sfFooterLeft}
\newcommand{\guideversion}{0.0.0}
\newcommand{\guidedate}{}
\newcommand{\sfFooterLeft}{\raisebox{-0.2mm}{\includegraphics[height=2.5mm]{brand/benny-light.pdf}}\hspace{2.5mm}{\sfMonoFont\fontsize{6.6}{8}\selectfont\color{sfMuted}\guidedate}}
\newcommand{\sfFooterRight}{{\sfMonoFont\fontsize{7}{8}\selectfont\color{sfMuted}\thepage}}
\renewcommand{\chaptermark}[1]{\markboth{\ifnum\c@secnumdepth>\m@ne\if@mainmatter\sfChapName~\thechapter\ \ \fi\fi #1}{}}
\renewcommand{\sectionmark}[1]{\markright{\ifnum\c@secnumdepth>\z@\thesection\ \ \fi #1}}

% ---- table of contents / lists ---------------------------------------------------------------
\RequirePackage[titles]{tocloft}
\renewcommand{\cftdot}{}
\renewcommand{\cftpartfont}{\sfTitleFont\large}\renewcommand{\cftpartpagefont}{\sfMonoFont\scriptsize}
\renewcommand{\cftchapfont}{\bfseries}\renewcommand{\cftchappagefont}{\sfMonoFont\scriptsize}
\renewcommand{\cftsecfont}{\small}\renewcommand{\cftsecpagefont}{\sfMonoFont\scriptsize}
\renewcommand{\cftfigfont}{\small}\renewcommand{\cftfigpagefont}{\sfMonoFont\scriptsize}
\renewcommand{\cfttabfont}{\small}\renewcommand{\cfttabpagefont}{\sfMonoFont\scriptsize}
\setlength{\cftbeforepartskip}{18pt}\setlength{\cftbeforechapskip}{6pt}
\setlength{\cftchapnumwidth}{2.2em}\setlength{\cftsecnumwidth}{2.8em}
\setlength{\cftfignumwidth}{3em}\setlength{\cfttabnumwidth}{3em}
\renewcommand{\cftfigpresnum}{\sfMonoFont\scriptsize FIG~}\renewcommand{\cfttabpresnum}{\sfMonoFont\scriptsize TBL~}
\setlength{\cftfigindent}{0pt}\setlength{\cfttabindent}{0pt}
\renewcommand{\cftpartleader}{\hfill}\renewcommand{\cftchapleader}{\hfill}
\renewcommand{\cftsecleader}{\hfill}\renewcommand{\cftfigleader}{\hfill}\renewcommand{\cfttableader}{\hfill}
\renewcommand{\contentsname}{Contents}
\renewcommand{\listfigurename}{Figures}
\renewcommand{\listtablename}{Tables}

% ---- index ----------------------------------------------------------------------------------------
\RequirePackage[noautomatic]{imakeidx}
\makeindex[intoc,title=Index,options=-s orionguide.ist]

% ---- links, bookmarks, PDF metadata (set in main.tex) -------------------------------------------
\RequirePackage[unicode,hyperfootnotes=false]{hyperref}
\hypersetup{colorlinks=true,linkcolor=sfBlue,citecolor=sfBlue,urlcolor=sfBlue,bookmarksnumbered=true,
  pdfdisplaydoctitle=true,pdfpagelayout=TwoPageRight,breaklinks=true}
\RequirePackage{bookmark}
\urlstyle{same}
\RequirePackage{xurl}

% ---- title page and colophon (macros are set in main.tex) ------------------------------------------
\newcommand{\guidetitle}{}\newcommand{\guidesubtitle}{}\newcommand{\guideauthor}{}
\newcommand{\guidecommit}{}\newcommand{\guideLicenseName}{MIT License}\newcommand{\guideLicenseURL}{}
\newcommand{\guideCopyright}{}
\newcommand{\sfMakeTitle}{%
  \begin{titlepage}
  \thispagestyle{empty}
  \newgeometry{left=27mm,right=27mm,top=30mm,bottom=28mm}
  \noindent\sfLabel{User guide}\hfill{\sfMonoFont\scriptsize\color{sfMuted}\MakeUppercase{v\guideversion}}\par
  \vspace{2.5mm}{\color{sfHair}\hrule height 0.4pt}\par
  \vspace{32mm}
  \includegraphics[height=13mm]{brand/mark.pdf}\par\vspace{9mm}
  {\raggedright\sfTitleFont\fontsize{40}{45}\selectfont\color{sfInk}\guidetitle\par}
  \vspace{7mm}
  {\fontsize{15}{21}\selectfont\color{sfMuted}\guidesubtitle\par}
  \vfill
  \noindent\begin{minipage}[b]{0.6\textwidth}
    {\sfMonoFont\scriptsize\color{sfMuted}\MakeUppercase{Author}}\par\vspace{3mm}
    \includegraphics[height=6.2mm]{brand/benny-light.pdf}\par\vspace{2.2mm}
    {\color{sfBlueFill}\rule{26mm}{1.5pt}}\par
  \end{minipage}\hfill
  \begin{minipage}[b]{0.3\textwidth}\raggedleft
    {\sfMonoFont\scriptsize\color{sfMuted}\guidedate\\[2pt]REV~\guidecommit}\par
  \end{minipage}
  \restoregeometry
  \end{titlepage}}
\newcommand{\sfColophon}{%
  \thispagestyle{empty}
  \null\vfill
  {\small\setlength{\parskip}{5pt}
  \sfLabel{Colophon}\par
  \guidetitle, version \guideversion. Built \guidedate\ from commit \texttt{\guidecommit}.\par
  \guideCopyright\par
  ORION and this guide are released under the \href{\guideLicenseURL}{\guideLicenseName}; the full text is in
  Appendix~\ref{license}. OpenFOAM is a separate GPL program, driven by ORION as an external process.\par
  Typeset with XeLaTeX in IBM Plex Sans, IBM Plex Serif and IBM Plex Mono (SIL Open Font License 1.1).
  The \texttt{.tex} source, images, fonts and bibliography are available as a separate download.\par}
  \clearpage}
\endinput
