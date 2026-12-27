Judge, a command line tool for deciding what given input is best based on given criteria.
Uses an internal LLM, where the model and reasoning level is decided by the policy.

AI Agents use the tool to evaluate how their own creations match up against a target.
Judge isolates the internal LLM, using strict interfaces and permissions to make sure that the agent cannot influence the internal models decision making.

The main use case will be for images, but can be used for any sort of file as long as an LLM can understand it.

Judge will allow a user to create a policy that defines the criteria for evaluation, the type of input that is allowed submitted (with requirements that can be checked by judge itself, not the LLM, such as image size, file type, etc...)

Policies can also be set up to run custom scripts that provide the input instead of the AI Agents providing it directly, so that the source of the image can be more trusted instead of an AI agent using and image gen tool to trick the judge.
