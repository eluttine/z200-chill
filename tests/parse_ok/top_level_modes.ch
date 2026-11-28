SYNMODE TopLevel = MODULE SPEC
  GRANT Value;
  DCL Value INT;
END TopLevel;

SYNMODE TopLevel = MODULE BODY
  DCL hidden INT;
END TopLevel;

SYNMODE TopRegion = REGION SPEC
  GRANT x;
  DCL x INT;
END TopRegion;

SYNMODE TopRegion = REGION BODY
END TopRegion;

NEWMODE Alias = INT;

SYNMODE Reimplemented = REGION SPEC
  P: PROC() REIMPLEMENT END P;
END Reimplemented;
